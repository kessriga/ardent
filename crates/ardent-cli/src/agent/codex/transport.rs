use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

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

pub(super) struct Server {
    process: Child,
    input: ChildStdin,
    output: Receiver<io::Result<Value>>,
    scratch: TempDir,
    next_id: u64,
}

impl Server {
    pub(super) fn start(project: &Path) -> io::Result<Self> {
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
        let startup = command()?.arg("--print-startup-config").output()?;
        if !startup.status.success() {
            return Err(io::Error::other(
                "Codex could not verify its startup configuration",
            ));
        }
        let startup: Value = serde_json::from_slice(&startup.stdout).map_err(io::Error::other)?;
        if startup["appServerVersion"] != "0.173.0" {
            return Err(io::Error::other(
                "Ardent agent sessions require Codex CLI 0.173.0",
            ));
        }
        if !startup
            .pointer("/configRequirements/requirements")
            .is_some_and(|settings| !super::managed_tools_or_provider(settings))
        {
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
        let input = process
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
        if let Err(error) = reader {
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

    pub(super) fn send(&mut self, message: &Value) -> io::Result<()> {
        serde_json::to_writer(&mut self.input, message)?;
        self.input.write_all(b"\n")?;
        self.input.flush()
    }

    pub(super) fn receive(&self, tools: &impl Tools) -> io::Result<Value> {
        loop {
            if let Some(message) = self.poll(tools)? {
                return Ok(message);
            }
        }
    }

    pub(super) fn poll(&self, tools: &impl Tools) -> io::Result<Option<Value>> {
        if tools.cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Agent request cancelled",
            ));
        }
        match self.output.recv_timeout(Duration::from_millis(100)) {
            Ok(message) => message.map(Some),
            Err(RecvTimeoutError::Disconnected) => {
                Err(io::Error::other("Codex App Server closed the session"))
            }
            Err(RecvTimeoutError::Timeout) => Ok(None),
        }
    }

    pub(super) fn request(
        &mut self,
        method: &str,
        params: Value,
        tools: &impl Tools,
    ) -> io::Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"id":id,"method":method,"params":params}))?;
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
