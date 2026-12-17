use ardent_execution as execution;
use std::collections::VecDeque;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Seek};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc;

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
    process: Option<Child>,
    input: ChildStdin,
    output: mpsc::Receiver<io::Result<String>>,
    pending: VecDeque<String>,
    pending_bytes: usize,
    scratch: TempDir,
    next_id: u64,
}

// Limit both the payload and queue overhead while waiting for the other pipe.
fn check_pending(bytes: usize, lines: usize) -> io::Result<()> {
    if bytes > 8 * 1024 * 1024 || lines > 8192 {
        return Err(io::Error::other("Too much pending Codex output"));
    }
    Ok(())
}

// Keep draining notifications while a large tool result fills the other pipe.
fn read_output(stdout: ChildStdout) -> io::Result<mpsc::Receiver<io::Result<String>>> {
    let (sender, receiver) = mpsc::channel(16);
    execution::background(async move {
        let mut lines = BufReader::new(stdout).lines();
        loop {
            let line = tokio::select! {
                _ = sender.closed() => return,
                result = lines.next_line() => result.transpose(),
            };
            let Some(line) = line else { return };
            let failed = line.is_err();
            if sender.send(line).await.is_err() || failed {
                return;
            }
        }
    })?;
    Ok(receiver)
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
        super::check_managed_requirements(requirements)?;
        let process = execution::wait(async {
            command()?
                .kill_on_drop(true)
                .args(["--listen", "stdio://"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
        })?
        .map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("Cannot start Codex App Server: {error}"),
            )
        })?;
        Self::from_child(process, scratch)
    }

    fn from_child(mut process: Child, scratch: TempDir) -> io::Result<Self> {
        let stdin = process
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("Codex stdin unavailable"))?;
        let stdout = process
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("Codex stdout unavailable"))?;
        Ok(Self {
            process: Some(process),
            input: stdin,
            output: read_output(stdout)?,
            pending: VecDeque::new(),
            pending_bytes: 0,
            scratch,
            next_id: 0,
        })
    }

    pub(super) fn cwd(&self) -> &Path {
        self.scratch.path()
    }

    pub(super) fn send(&mut self, message: Value, tools: &impl Tools) -> io::Result<()> {
        let mut bytes = serde_json::to_vec(&message)?;
        bytes.push(b'\n');
        execution::wait(async {
            let write = tokio::time::timeout(Duration::from_secs(30), self.input.write_all(&bytes));
            tokio::pin!(write);
            let mut closed = false;
            loop {
                check(tools)?;
                tokio::select! {
                    result = &mut write => return result.map_err(|_| {
                        io::Error::new(io::ErrorKind::TimedOut, "Codex stopped reading its input")
                    })?,
                    line = self.output.recv(), if !closed => {
                        let Some(line) = line else {closed=true;continue};
                        let line = line?;
                        check_pending(self.pending_bytes + line.len(), self.pending.len() + 1)?;
                        self.pending_bytes += line.len();
                        self.pending.push_back(line);
                    }
                    _ = tokio::time::sleep(Duration::from_millis(50)) => (),
                }
            }
        })?
    }

    pub(super) fn receive(&mut self, tools: &impl Tools) -> io::Result<Value> {
        loop {
            if let Some(message) = self.poll(tools)? {
                return Ok(message);
            }
        }
    }

    pub(super) fn poll(&mut self, tools: &impl Tools) -> io::Result<Option<Value>> {
        check(tools)?;
        let result = if let Some(line) = self.pending.pop_front() {
            self.pending_bytes -= line.len();
            Ok(Some(Ok(line)))
        } else {
            execution::wait(async {
                tokio::time::timeout(Duration::from_millis(100), self.output.recv()).await
            })?
        };
        check(tools)?;
        match result {
            Err(_) => Ok(None),
            Ok(Some(line)) => serde_json::from_str(&line?)
                .map(Some)
                .map_err(io::Error::other),
            Ok(None) => Err(io::Error::other("Codex App Server closed the session")),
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
        self.send(json!({"id":id,"method":method,"params":params}), tools)?;
        let mut early = VecDeque::new();
        let mut bytes = 0;
        loop {
            let response = self.receive(tools)?;
            if response.get("method").is_some() && response.get("id").is_some() {
                return Err(io::Error::other("Codex requested an unexpected capability"));
            }
            // The server can finish before acknowledging the start request.
            if matches!(
                (method, response["method"].as_str()),
                ("turn/start", Some("item/completed" | "turn/completed"))
                    | ("account/login/start", Some("account/login/completed"))
            ) {
                let line = response.to_string();
                bytes += line.len();
                check_pending(
                    self.pending_bytes + bytes,
                    self.pending.len() + early.len() + 1,
                )?;
                early.push_back(line);
                continue;
            }
            if response["id"].as_u64() == Some(id) {
                if !early.is_empty() {
                    early.append(&mut self.pending);
                    self.pending = early;
                    self.pending_bytes += bytes;
                }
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

fn check(tools: &impl Tools) -> io::Result<()> {
    if tools.cancelled() || execution::cancelled() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Agent request cancelled",
        ));
    }
    Ok(())
}

fn startup_config(mut command: Command, cancelled: impl Fn() -> bool) -> io::Result<Value> {
    let mut output = tempfile::tempfile()?;
    let mut child = execution::wait(async {
        command
            .kill_on_drop(true)
            .arg("--print-startup-config")
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(Stdio::null())
            .spawn()
    })??;
    let deadline = Instant::now() + Duration::from_secs(30);
    let result = execution::wait(async {
        loop {
            if cancelled() || execution::cancelled() {
                break Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Planning cancelled",
                ));
            }
            if Instant::now() >= deadline {
                break Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Codex startup check timed out",
                ));
            }
            tokio::select! {
                status=child.wait()=>break status,
                _=tokio::time::sleep(Duration::from_millis(50))=>(),
            }
        }
    })?;
    let status = result.inspect_err(|_| {
        let _ = execution::wait(child.kill());
    })?;
    if !status.success() {
        return Err(io::Error::other(
            "Codex app-server could not verify Ardent’s isolated settings with --print-startup-config",
        ));
    }
    output.rewind()?;
    serde_json::from_reader(output).map_err(io::Error::other)
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(mut child) = self.process.take() {
            let _ = child.start_kill();
            let _ = execution::wait(child.wait());
        }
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
    struct Stalled(std::cell::Cell<u8>);
    impl Tools for Stalled {
        fn call(&mut self, _: &str, _: Value) -> io::Result<Value> {
            Err(io::Error::other("unexpected tool"))
        }
        fn status(&mut self, _: &str) {}
        fn cancelled(&self) -> bool {
            let checks = self.0.get();
            self.0.set(checks + 1);
            checks > 0
        }
    }

    struct Deadline(Instant);
    impl Tools for Deadline {
        fn call(&mut self, _: &str, _: Value) -> io::Result<Value> {
            Err(io::Error::other("unexpected tool"))
        }
        fn status(&mut self, _: &str) {}
        fn cancelled(&self) -> bool {
            Instant::now() >= self.0
        }
    }

    #[test]
    fn keeps_early_completions_in_order_until_the_start_reply() -> io::Result<()> {
        let child = execution::wait(async {
            Command::new("python3")
                .args([
                    "-c",
                    r#"
import json, sys
for methods in [["item/completed", "turn/completed"], ["account/login/completed"]]:
    request = json.loads(sys.stdin.readline())
    for method in methods:
        print(json.dumps({"method": method}))
    print(json.dumps({"id": request["id"], "result": {}}))
    print(json.dumps({"method": "later"}), flush=True)
"#,
                ])
                .kill_on_drop(true)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
        })??;
        let mut server = Server::from_child(child, tempfile::tempdir()?)?;
        let tools = Deadline(Instant::now() + Duration::from_secs(5));
        server.request("turn/start", json!({}), &tools)?;
        for method in ["item/completed", "turn/completed", "later"] {
            assert_eq!(server.receive(&tools)?["method"], method);
        }
        server.request("account/login/start", json!({}), &tools)?;
        assert_eq!(server.receive(&tools)?["method"], "account/login/completed");
        assert_eq!(server.receive(&tools)?["method"], "later");
        assert_eq!(server.pending_bytes, 0);
        Ok(())
    }

    #[test]
    fn drains_a_burst_of_notifications_while_sending_a_large_tool_result() -> io::Result<()> {
        let child = execution::wait(async {
            Command::new("python3")
                .args([
                    "-c",
                    r#"
import json, sys
print(json.dumps({"notice": "n" * 300000}), flush=True)
for i in range(64):
    print(json.dumps({"sequence":i,"notice":"x"*16384}),flush=True)
print(json.dumps({"length": len(json.loads(sys.stdin.readline())["text"])}), flush=True)
"#,
                ])
                .kill_on_drop(true)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
        })??;
        let mut server = Server::from_child(child, tempfile::tempdir()?)?;
        let tools = Deadline(Instant::now() + Duration::from_secs(5));
        server.send(json!({"text":"x".repeat(300000)}), &tools)?;
        assert_eq!(
            server.receive(&tools)?["notice"].as_str().map(str::len),
            Some(300000)
        );
        for i in 0..64 {
            assert_eq!(server.receive(&tools)?["sequence"], i);
        }
        assert_eq!(server.receive(&tools)?["length"], 300000);
        Ok(())
    }

    #[test]
    fn cancellation_closes_stalled_agent_pipes_and_reaps_the_process() -> io::Result<()> {
        use rustix::process::{self, Pid};
        for write in [false, true] {
            let child = execution::wait(async {
                Command::new("sh")
                    .args(["-c", "printf '{'; exec sleep 30"])
                    .kill_on_drop(true)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
            })??;
            let pid = Pid::from_raw(child.id().expect("started") as i32).expect("positive pid");
            let mut server = Server::from_child(child, tempfile::tempdir()?)?;
            let tools = Stalled(std::cell::Cell::new(0));
            let result = if write {
                server.send(json!({"text":"x".repeat(4<<20)}), &tools)
            } else {
                server.receive(&tools).map(drop)
            };
            assert_eq!(
                result.expect_err("cancelled").kind(),
                io::ErrorKind::Interrupted
            );
            drop(server);
            assert_eq!(
                process::test_kill_process(pid),
                Err(rustix::io::Errno::SRCH)
            );
        }
        Ok(())
    }

    #[test]
    fn cancels_an_unresponsive_startup_probe() {
        let mut command = Command::new("sh");
        command.args(["-c", "exec sleep 30"]);
        let error = startup_config(command, || true).expect_err("probe should be cancelled");
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }
}
