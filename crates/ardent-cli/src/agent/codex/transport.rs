use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, BufRead, BufReader, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;

use super::Tools;
use crate::xdg;

pub(super) const DISABLED: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "hooks",
    "apps",
    "plugins",
    "multi_agent",
    "multi_agent_v2",
    "browser_use",
    "computer_use",
    "image_generation",
    "code_mode",
    "code_mode_only",
    "view_image",
    "goals",
];

struct Outgoing {
    message: Value,
    written: mpsc::Sender<io::Result<()>>,
}

pub(super) struct Server {
    process: Child,
    input: mpsc::Sender<Outgoing>,
    output: Receiver<io::Result<Value>>,
    scratch: TempDir,
    next_id: u64,
}

impl Server {
    pub(super) fn start(project: &Path, tools: &impl Tools) -> io::Result<Self> {
        let data = xdg::home("XDG_DATA_HOME", ".local/share")
            .ok_or_else(|| io::Error::other("Cannot locate the Ardent user data directory"))?;
        let state = data.join("ardent").join("codex");
        secure_directory(&state)?;
        // A state-local config could redirect SQLite or logs before the first RPC.
        match state.join("config.toml").symlink_metadata() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
            Ok(_) => {
                return Err(io::Error::other(
                    "Ardent's Codex state directory contains a user configuration",
                ));
            }
        }
        let scratch = tempfile::tempdir_in(&state)?;
        let search = external_path(project)?;
        let binary = external_program("codex", &search, project)?;
        let command = || server_command(&binary, &search, scratch.path(), &state);
        let startup = startup_config(command()?, || tools.cancelled())?;
        let requirements = startup
            .pointer("/configRequirements/requirements")
            .ok_or_else(|| {
                io::Error::other("Codex app-server did not report managed requirements at startup")
            })?;
        if super::managed_tools_or_provider(requirements) {
            return Err(io::Error::other(
                "Managed Codex tools or providers conflict with project-tool isolation",
            ));
        }
        let mut process = command()?
            .args(["--listen", "stdio://"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("Cannot start Codex App Server: {error}"),
                )
            })?;
        let mut stdin = process
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("Codex stdin unavailable"))?;
        let stdout = process
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("Codex stdout unavailable"))?;
        let (sender, output) = mpsc::sync_channel(16);
        let reader = thread::Builder::new()
            .name("ardent-codex-output".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let message =
                        line.and_then(|s| serde_json::from_str(&s).map_err(io::Error::other));
                    if sender.send(message).is_err() {
                        break;
                    }
                }
            });
        let (input, outgoing) = mpsc::channel::<Outgoing>();
        let workers = reader.and_then(|_| {
            thread::Builder::new()
                .name("ardent-codex-input".into())
                .spawn(move || {
                    for request in outgoing {
                        let sent = serde_json::to_writer(&mut stdin, &request.message)
                            .map_err(io::Error::from)
                            .and_then(|()| stdin.write_all(b"\n"))
                            .and_then(|()| stdin.flush());
                        if request.written.send(sent).is_err() {
                            break;
                        }
                    }
                })
        });
        if let Err(error) = workers {
            let _ = process.kill();
            let _ = process.wait();
            return Err(error);
        }
        Ok(Self {
            process,
            input,
            output,
            scratch,
            next_id: 0,
        })
    }

    pub(super) fn cwd(&self) -> &Path {
        self.scratch.path()
    }

    pub(super) fn send(&self, message: Value, tools: &impl Tools) -> io::Result<()> {
        let (written, result) = mpsc::channel();
        self.input
            .send(Outgoing { message, written })
            .map_err(|_| io::Error::other("Codex input closed"))?;
        loop {
            if let Some(()) = poll(&result, tools)? {
                return Ok(());
            }
        }
    }

    pub(super) fn receive(&self, tools: &impl Tools) -> io::Result<Value> {
        loop {
            if let Some(message) = self.poll(tools)? {
                return Ok(message);
            }
        }
    }

    pub(super) fn poll(&self, tools: &impl Tools) -> io::Result<Option<Value>> {
        poll(&self.output, tools)
    }

    pub(super) fn request(
        &mut self,
        method: &str,
        params: Value,
        tools: &impl Tools,
    ) -> io::Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"id":id,"method":method,"params":params}), tools)?;
        loop {
            let response = self.receive(tools)?;
            if response.get("method").is_some() && response.get("id").is_some() {
                return Err(io::Error::other("Codex requested an unexpected capability"));
            }
            if response["id"].as_u64() == Some(id) {
                if response.get("error").is_some() {
                    let diagnostic = response
                        .pointer("/error/message")
                        .and_then(Value::as_str)
                        .unwrap_or("request failed");
                    return Err(io::Error::other(format!("Codex {method}: {diagnostic}")));
                }
                return response
                    .get("result")
                    .cloned()
                    .ok_or_else(|| io::Error::other("Invalid Codex reply"));
            }
        }
    }
}

fn poll<T>(receiver: &Receiver<io::Result<T>>, tools: &impl Tools) -> io::Result<Option<T>> {
    if tools.cancelled() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Agent request cancelled",
        ));
    }
    match receiver.recv_timeout(Duration::from_millis(100)) {
        Ok(message) => message.map(Some),
        Err(RecvTimeoutError::Disconnected) => {
            Err(io::Error::other("Codex App Server closed the session"))
        }
        Err(RecvTimeoutError::Timeout) => Ok(None),
    }
}

fn startup_config(mut command: Command, cancelled: impl Fn() -> bool) -> io::Result<Value> {
    let mut output = tempfile::tempfile()?;
    let mut child = command
        .arg("--print-startup-config")
        .stdin(Stdio::null())
        .stdout(output.try_clone()?)
        .stderr(Stdio::null())
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => {
                return Err(io::Error::other(
                    "Codex app-server could not verify Ardent’s isolated settings with --print-startup-config",
                ));
            }
            Ok(None) if !cancelled() && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(50))
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();
                result?;
                return Err(if cancelled() {
                    io::Error::new(io::ErrorKind::Interrupted, "Planning cancelled")
                } else {
                    io::Error::new(io::ErrorKind::TimedOut, "Codex startup check timed out")
                });
            }
        }
    }
    output.rewind()?;
    serde_json::from_reader(output).map_err(io::Error::other)
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn secure_directory(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(path)
}

pub(super) fn external_path(project: &Path) -> io::Result<OsString> {
    let path = env::var_os("PATH").unwrap_or_default();
    let directories = env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .filter_map(|p| p.canonicalize().ok())
        .filter(|p| !p.starts_with(project));
    env::join_paths(directories).map_err(io::Error::other)
}

pub(super) fn external_program(name: &str, path: &OsStr, project: &Path) -> io::Result<PathBuf> {
    let executable = format!("{name}{}", env::consts::EXE_SUFFIX);
    env::split_paths(path)
        .filter(|directory| directory.is_absolute())
        .filter_map(|directory| directory.join(&executable).canonicalize().ok())
        .find(|candidate| !candidate.starts_with(project) && executable_file(candidate))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("Cannot find {name} outside the project on PATH"),
            )
        })
}

fn executable_file(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    metadata.is_file()
}

fn server_command(
    binary: &Path,
    search: &OsStr,
    directory: &Path,
    state: &Path,
) -> io::Result<Command> {
    let mut command = Command::new(binary);
    command.env_clear();
    for key in ["SystemRoot", "WINDIR", "LANG", "LC_ALL"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command
        .current_dir(directory)
        .env("PATH", search)
        .env("HOME", directory)
        .env("USERPROFILE", directory)
        .env("CODEX_HOME", state)
        .env("XDG_CONFIG_HOME", directory)
        .env("TMPDIR", directory)
        .env("TEMP", directory)
        .env("TMP", directory)
        .args([
            "app-server",
            "--strict-config",
            "-c",
            "forced_login_method=\"chatgpt\"",
            "-c",
            "web_search=\"disabled\"",
            "-c",
            "cli_auth_credentials_store=\"file\"",
            "--enable",
            "skip_host_skill_discovery",
        ]);
    let dir = serde_json::to_string(directory).map_err(io::Error::other)?;
    command
        .arg("-c")
        .arg(format!("sqlite_home={dir}"))
        .arg("-c")
        .arg(format!("log_dir={dir}"));
    for name in DISABLED {
        command.args(["--disable", name]);
    }

    Ok(command)
}

#[cfg(all(test, unix))]
mod startup_tests {
    use super::*;
    #[test]
    fn cancels_an_unresponsive_startup_probe() {
        let mut command = Command::new("sh");
        command.args(["-c", "exec sleep 30"]);
        let error = startup_config(command, || true).expect_err("probe should be cancelled");
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }
}
