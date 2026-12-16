//! A project-owned LSP connection. Server requests never grant filesystem access.

use ardent_execution as execution;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::mpsc::{self, Receiver};

use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_MESSAGE: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(super) enum Indexing {
    Eager,
    OnDemand,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Encoding {
    Utf8,
    Utf16,
    Utf32,
}

impl Encoding {
    fn units(self, ch: char) -> usize {
        match self {
            Self::Utf8 => ch.len_utf8(),
            Self::Utf16 => ch.len_utf16(),
            Self::Utf32 => 1,
        }
    }

    pub(crate) fn position(self, text: &str, byte: usize) -> io::Result<Value> {
        for (line, (start, content)) in lines(text).enumerate() {
            if let Some(prefix) = byte.checked_sub(start).and_then(|i| content.get(..i)) {
                let character: usize = prefix.chars().map(|ch| self.units(ch)).sum();
                return Ok(json!({"line":line, "character":character}));
            }
        }
        Err(invalid("Byte offset has no LSP position"))
    }
}

/// Byte offsets of line starts in one verified source revision.
pub(super) struct IndexedText<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> IndexedText<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            text,
            starts: lines(text).map(|(start, _)| start).collect(),
        }
    }

    pub(super) fn slice(&self, range: std::ops::Range<usize>) -> Option<&'a str> {
        self.text.get(range)
    }

    pub(super) fn byte(&self, encoding: Encoding, position: &Value) -> io::Result<usize> {
        let index = |field: &str| {
            position[field]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| invalid("Invalid LSP position"))
        };
        let line = index("line")?;
        let &start = self
            .starts
            .get(line)
            .ok_or_else(|| invalid("LSP line outside file"))?;
        let end = self
            .starts
            .get(line + 1)
            .copied()
            .unwrap_or(self.text.len());
        let content = self.text[start..end].trim_end_matches(['\r', '\n']);
        let target = index("character")?;
        if encoding == Encoding::Utf8 {
            return content
                .get(..target)
                .map(|_| start + target)
                .ok_or_else(|| invalid("LSP column outside line or inside a character"));
        }
        let mut units = 0;
        for (offset, ch) in content.char_indices() {
            if units == target {
                return Ok(start + offset);
            }
            units += encoding.units(ch);
        }
        if units == target {
            return Ok(start + content.len());
        }
        Err(invalid("LSP column outside line or inside a character"))
    }
}

fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut offset = Some(0);
    std::iter::from_fn(move || {
        let start = offset.take()?;
        let rest = &text[start..];
        let end = rest.find(['\n', '\r']).unwrap_or(rest.len());
        if let Some(separator) = rest.as_bytes().get(end) {
            let crlf = *separator == b'\r' && rest.as_bytes().get(end + 1) == Some(&b'\n');
            offset = Some(start + end + 1 + usize::from(crlf));
        }
        Some((start, &rest[..end]))
    })
}

pub(crate) fn file_uri(path: &Path) -> io::Result<String> {
    if !path.is_absolute() {
        return Err(invalid("Language server path must be absolute"));
    }
    let path = path
        .to_str()
        .ok_or_else(|| invalid("Non-UTF-8 language server path"))?;
    #[cfg(windows)]
    let path = {
        let path = path
            .strip_prefix(r"\\?\")
            .unwrap_or(path)
            .replace('\\', "/");
        if !path.as_bytes().get(1).is_some_and(|c| *c == b':') {
            return Err(invalid("Expected a local drive path"));
        }
        format!("/{path}")
    };
    let mut uri = String::from("file://");
    for &byte in path.as_bytes() {
        match byte {
            b'/' | b':' | b'-' | b'.' | b'_' | b'~' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                uri.push(char::from(byte))
            }
            _ => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                uri.push('%');
                uri.push(char::from(HEX[usize::from(byte >> 4)]));
                uri.push(char::from(HEX[usize::from(byte & 15)]));
            }
        }
    }
    Ok(uri)
}

pub(crate) fn uri_path(uri: &str) -> io::Result<PathBuf> {
    let path = uri
        .strip_prefix("file:")
        .ok_or_else(|| invalid("Expected file URI"))?;
    let path = path.strip_prefix("//").unwrap_or(path);
    let path = if uri.starts_with("file://localhost/") {
        &path["localhost".len()..]
    } else {
        path
    };
    if !path.starts_with('/') || path.starts_with("//") || path.contains(['?', '#']) {
        return Err(invalid(
            "Expected a local file URI without a query or fragment",
        ));
    }
    let mut bytes = path.bytes();
    let mut decoded = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let mut digit = || {
                bytes
                    .next()
                    .and_then(|b| char::from(b).to_digit(16))
                    .ok_or_else(|| invalid("Invalid escape in file URI"))
            };
            decoded.push((digit()? * 16 + digit()?) as u8);
        } else {
            decoded.push(byte);
        }
    }
    let path = String::from_utf8(decoded).map_err(invalid)?;
    if path.contains('\0') || path.starts_with("//") {
        return Err(invalid("Invalid local file URI"));
    }
    #[cfg(windows)]
    let path = path
        .strip_prefix('/')
        .ok_or_else(|| invalid("Expected local drive in file URI"))?;
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err(invalid("Expected an absolute local file URI"));
    }
    Ok(path)
}

pub(crate) struct Session {
    retired: Arc<AtomicBool>,
    child: Option<Child>,
    input: ChildStdin,
    output: Receiver<io::Result<Value>>,
    next_id: u64,
    pub(crate) capabilities: Value,
    pub(crate) encoding: Encoding,
}

impl Session {
    pub(crate) fn is_running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }

    pub(super) fn start(
        executable: &Path,
        root: &Path,
        indexing: Indexing,
        active: &dyn Fn() -> bool,
        retired: Arc<AtomicBool>,
    ) -> io::Result<Self> {
        if !active() || retired.load(Ordering::Acquire) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Language server startup canceled",
            ));
        }
        if !executable.is_absolute() {
            return Err(invalid(
                "Resolve the language server executable before starting it",
            ));
        }
        let uri = file_uri(root)?;
        let mut session = execution::wait(async { Self::spawn(executable, retired) })??;
        session.initialize(root, &uri, indexing, active)?;
        Ok(session)
    }

    fn spawn(executable: &Path, retired: Arc<AtomicBool>) -> io::Result<Self> {
        let mut child = Command::new(executable)
            // A toolchain shim must resolve the user's server independently of project overrides.
            .current_dir(
                executable
                    .parent()
                    .ok_or_else(|| invalid("Missing executable directory"))?,
            )
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let input = child
            .stdin
            .take()
            .ok_or_else(|| invalid("Missing language server stdin"))?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| invalid("Missing language server stdout"))?;
        let (send, incoming) = mpsc::channel(4);
        execution::background(async move {
            let mut reader = BufReader::new(output);
            loop {
                let message = tokio::select! {
                    _ = send.closed()=>return,
                    msg=read_message(&mut reader)=>msg,
                };
                if message.as_ref().is_ok_and(|value| {
                    value.get("id").is_none() && value["method"] != "experimental/serverStatus"
                }) {
                    continue;
                }
                let failed = message.is_err();
                if send.send(message).await.is_err() || failed {
                    return;
                }
            }
        })?;
        Ok(Self {
            retired,
            child: Some(child),
            input,
            output: incoming,
            next_id: 0,
            capabilities: Value::Null,
            encoding: Encoding::Utf16,
        })
    }

    fn initialize(
        &mut self,
        root: &Path,
        uri: &str,
        indexing: Indexing,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let params = json!({
            "processId": std::process::id(),
            "clientInfo":{"name":"Ardent"},
            "rootUri":uri,
            "workspaceFolders":[{"uri":uri,"name":root.file_name().and_then(|n|n.to_str()).unwrap_or("project")}],
            "capabilities":{
                "general":{"positionEncodings":["utf-8","utf-16","utf-32"]},
                "workspace":{"workspaceEdit":{"documentChanges":true,"resourceOperations":["rename"]}, "applyEdit":false},
                "textDocument":{
                    "definition":{"linkSupport":true},
                    "rename":{"prepareSupport":true,"prepareSupportDefaultBehavior":1},
                    "codeAction":{"disabledSupport":true,"codeActionLiteralSupport":{"codeActionKind":{"valueSet":["refactor","refactor.extract","refactor.inline","refactor.rewrite"]}}}
                },
                "experimental":{"serverStatusNotification":true}
            },
            "initializationOptions":{
                "cachePriming":{"enable":matches!(indexing, Indexing::Eager)},
                "cargo":{"buildScripts":{"enable":false}}, "procMacro":{"enable":false},"checkOnSave":false
            }
        });
        let result = self.request("initialize", params, active)?;
        let capabilities = result
            .get("capabilities")
            .filter(|c| c.is_object())
            .ok_or_else(|| invalid("Missing language server capabilities"))?;
        self.encoding = match capabilities.get("positionEncoding").map(Value::as_str) {
            None | Some(Some("utf-16")) => Encoding::Utf16,
            Some(Some("utf-8")) => Encoding::Utf8,
            Some(Some("utf-32")) => Encoding::Utf32,
            _ => return Err(invalid("Unsupported language server position encoding")),
        };
        self.capabilities = capabilities.clone();
        self.notify("initialized", json!({}), active)?;
        if result.pointer("/serverInfo/name").and_then(Value::as_str) == Some("rust-analyzer") {
            self.await_rust_workspace(active)?;
        }
        Ok(())
    }

    fn await_rust_workspace(&mut self, active: &dyn Fn() -> bool) -> io::Result<()> {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let message = self.receive(active, deadline)?;
            if message["method"] == "experimental/serverStatus"
                && message["params"]["quiescent"] == true
            {
                if message["params"]["health"] == "error" {
                    return Err(invalid(
                        message["params"]["message"]
                            .as_str()
                            .unwrap_or("Rust workspace loading failed"),
                    ));
                }
                return Ok(());
            }
            self.callback(&message, active, deadline)?;
        }
    }

    fn receive(&mut self, active: &dyn Fn() -> bool, deadline: Instant) -> io::Result<Value> {
        wait(
            async {
                self.output.recv().await.ok_or_else(|| {
                    io::Error::new(io::ErrorKind::BrokenPipe, "Language server disconnected")
                })?
            },
            &|| active() && !self.retired.load(Ordering::Acquire),
            deadline,
        )
        .inspect_err(|_| self.stop())
    }

    fn send(
        &mut self,
        message: Value,
        active: &dyn Fn() -> bool,
        deadline: Instant,
    ) -> io::Result<()> {
        wait(
            write_message(&mut self.input, &message),
            &|| active() && !self.retired.load(Ordering::Acquire),
            deadline,
        )
        .inspect_err(|_| self.stop())
    }

    pub(crate) fn notify(
        &mut self,
        method: &str,
        params: Value,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        self.send(
            json!({"jsonrpc":"2.0","method":method,"params":params}),
            active,
            Instant::now() + TIMEOUT,
        )
    }

    pub(crate) fn request(
        &mut self,
        method: &str,
        params: Value,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        let deadline = Instant::now() + TIMEOUT;
        self.send(
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}),
            active,
            deadline,
        )?;
        loop {
            let message = self.receive(active, deadline)?;
            if message.get("method").is_some() {
                self.callback(&message, active, deadline)
                    .inspect_err(|_| self.stop())?;
                continue;
            }
            if message["id"].as_u64() == Some(id) {
                if let Some(error) = message.get("error") {
                    let diagnostic = error["message"].as_str().unwrap_or("request failed");
                    return Err(io::Error::other(format!("{method}: {diagnostic}")));
                }
                return message
                    .get("result")
                    .cloned()
                    .ok_or_else(|| invalid("Invalid language server response"));
            }
        }
    }

    fn callback(
        &mut self,
        message: &Value,
        active: &dyn Fn() -> bool,
        deadline: Instant,
    ) -> io::Result<()> {
        let Some(id) = message.get("id") else {
            return Ok(());
        };
        let result = match message["method"].as_str() {
            Some("workspace/applyEdit") => {
                json!({"applied":false,"failureReason":"Ardent applies reviewed edits only"})
            }
            Some("window/workDoneProgress/create" | "window/showMessageRequest") => Value::Null,
            Some("workspace/configuration") => {
                let items = message["params"]["items"]
                    .as_array()
                    .ok_or_else(|| invalid("Invalid configuration request"))?;
                Value::Array(vec![Value::Null; items.len()])
            }
            _ => {
                return self.send(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unsupported client method"}}),active,deadline);
            }
        };
        self.send(
            json!({"jsonrpc":"2.0","id":id,"result":result}),
            active,
            deadline,
        )
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
            let _ = execution::background(async move {
                let _ = child.wait().await;
            });
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(super) fn interrupted() -> io::Error {
    io::Error::new(
        io::ErrorKind::Interrupted,
        "Language server request canceled",
    )
}

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

pub(super) fn wait<T>(
    operation: impl Future<Output = io::Result<T>>,
    active: &dyn Fn() -> bool,
    deadline: Instant,
) -> io::Result<T> {
    execution::wait(async {
        tokio::pin!(operation);
        loop {
            if !active() || execution::cancelled() || execution::stopping() {
                return Err(interrupted());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Language server timed out",
                ));
            }
            tokio::select! {
                _=execution::cancellation()=>return Err(interrupted()),
                result=&mut operation=>return result,
                _=tokio::time::sleep(remaining.min(Duration::from_millis(50)))=>(),
            }
        }
    })?
}

async fn read_message(reader: &mut (impl AsyncBufRead + Unpin)) -> io::Result<Value> {
    let mut headers = reader.take(8192);
    let mut line = String::new();
    let mut length: Option<usize> = None;
    loop {
        line.clear();
        if headers.read_line(&mut line).await? == 0 {
            return Err(invalid(
                "Language server closed its output or exceeded the header limit",
            ));
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| invalid("Malformed language server header"))?;
        if name.eq_ignore_ascii_case("Content-Length") {
            if length.is_some() {
                return Err(invalid("Duplicate language server Content-Length"));
            }
            length = Some(value.trim().parse().map_err(invalid)?);
        }
    }
    let length = length
        .filter(|n| *n <= MAX_MESSAGE)
        .ok_or_else(|| invalid("Missing or excessive language server Content-Length"))?;
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes).await?;
    let message: Value = serde_json::from_slice(&bytes)?;
    if message["jsonrpc"] != "2.0" {
        return Err(invalid("Expected a JSON-RPC 2.0 message"));
    }
    Ok(message)
}

async fn write_message(writer: &mut (impl AsyncWrite + Unpin), message: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(message)?;
    writer
        .write_all(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes())
        .await?;
    writer.write_all(&body).await?;
    writer.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_round_trip_across_line_endings_and_utf_encodings() -> io::Result<()> {
        let text = "a🌳é\r\nb\rc\n";
        let indexed = IndexedText::new(text);
        for (encoding, units) in [
            (Encoding::Utf8, 7),
            (Encoding::Utf16, 4),
            (Encoding::Utf32, 3),
        ] {
            let position = encoding.position(text, 7)?;
            assert_eq!(position, json!({"line":0,"character":units}));
            assert_eq!(indexed.byte(encoding, &position)?, 7);
            assert_eq!(
                indexed.byte(encoding, &json!({"line":3,"character":0}))?,
                13
            );
            assert_eq!(encoding.position(text, 9)?, json!({"line":1,"character":0}));
            assert!(encoding.position(text, 8).is_err());
            assert!(
                indexed
                    .byte(encoding, &json!({"line":0,"character":12}))
                    .is_err()
            );
        }
        assert!(
            indexed
                .byte(Encoding::Utf16, &json!({"line":0,"character":2}))
                .is_err()
        );
        Ok(())
    }

    #[tokio::test]
    async fn frame_round_trip_and_invalid_length() -> io::Result<()> {
        let message = json!({"jsonrpc":"2.0","id":1,"result":"é"});
        let mut frame = Vec::new();
        write_message(&mut frame, &message).await?;
        assert_eq!(read_message(&mut frame.as_slice()).await?, message);
        assert!(
            read_message(&mut b"Content-Length: 80000000\r\n\r\n".as_slice())
                .await
                .is_err()
        );
        Ok(())
    }

    #[tokio::test]
    async fn truncated_and_fragmented_replies_cannot_change_request_boundaries() -> io::Result<()> {
        let (mut writer, stream) = tokio::io::duplex(4);
        let mut reader = BufReader::new(stream);
        let message = json!({"jsonrpc":"2.0","id":9,"result":true});
        let send = async {
            write_message(&mut writer, &message).await?;
            writer.write_all(b"Content-Length: 21\r\n\r\n{").await?;
            writer.shutdown().await
        };
        let read = async {
            assert_eq!(read_message(&mut reader).await?, message);
            assert_eq!(
                read_message(&mut reader)
                    .await
                    .expect_err("partial body")
                    .kind(),
                io::ErrorKind::UnexpectedEof
            );
            Ok::<_, io::Error>(())
        };
        tokio::try_join!(send, read)?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn negotiates_capabilities_and_refuses_server_writes() -> io::Result<()> {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir()?;
        let executable = dir.path().join("test-language-server");
        let script = r#"#!/usr/bin/env python3
import json, sys

def read():
    line = sys.stdin.buffer.readline()
    length = int(line.partition(b':')[2])
    assert sys.stdin.buffer.readline() == b'\r\n'
    return json.loads(sys.stdin.buffer.read(length))

def send(msg):
    body = json.dumps(dict(jsonrpc="2.0", **msg)).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()

init = read()
assert init["method"] == "initialize"
assert init["params"]["initializationOptions"]["cachePriming"]["enable"] is False
send({"id":init["id"], "result":{"capabilities":{"positionEncoding":"utf-8","renameProvider":True}}})
assert read()["method"] == "initialized"
request = read()
send({"method":"workspace/applyEdit", "id":"write", "params":{"edit":{"changes":{}}}})
assert read()["result"]["applied"] is False
send({"id":request["id"], "result":[]})
"#;
        fs::write(&executable, script)?;
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700))?;
        let mut session = Session::start(
            &executable,
            dir.path(),
            Indexing::OnDemand,
            &|| true,
            Arc::default(),
        )?;
        assert_eq!(session.encoding, Encoding::Utf8);
        assert!(session.is_running());
        assert_eq!(session.capabilities["renameProvider"], true);
        assert_eq!(
            session.request("textDocument/codeAction", json!({}), &|| true)?,
            json!([])
        );
        assert!(
            session
                .request("textDocument/rename", json!({}), &|| true)
                .is_err()
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn cancellation_interrupts_a_silent_handshake() -> io::Result<()> {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir()?;
        let executable = dir.path().join("silent-server");
        fs::write(&executable, "#!/bin/sh\nexec sleep 30\n")?;
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700))?;
        let start = Instant::now();
        let result = Session::start(
            &executable,
            dir.path(),
            Indexing::Eager,
            &|| start.elapsed() < Duration::from_millis(100),
            Arc::default(),
        );
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::Interrupted));
        assert!(start.elapsed() < Duration::from_secs(5));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn cancellation_of_a_stalled_did_open_retires_the_transport() -> io::Result<()> {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir()?;
        let executable = dir.path().join("stalled-server");
        fs::write(
            &executable,
            include_bytes!("../../../tests/common/stalled_language_server.py"),
        )?;
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700))?;
        let mut session = Session::start(
            &executable,
            dir.path(),
            Indexing::OnDemand,
            &|| true,
            Arc::default(),
        )?;
        let document = json!({"textDocument": {"uri": "file:///a.rs", "languageId": "rust", "version": 1, "text": "a".repeat(4 * 1024 * 1024)}});
        let start = Instant::now();
        let checks = std::cell::Cell::new(0);
        let result = session.notify("textDocument/didOpen", document, &|| {
            checks.set(checks.get() + 1);
            checks.get() <= 2
        });
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::Interrupted));
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(!session.is_running());
        Ok(())
    }

    #[test]
    fn local_file_uri_round_trip() -> io::Result<()> {
        let root = std::env::temp_dir();
        let path = root.join("file name#%é.rs");
        let uri = file_uri(&path)?;
        assert!(uri.contains("file%20name%23%25%C3%A9.rs"));
        assert_eq!(uri_path(&uri)?, path);
        for invalid in [
            "file://other-host/path",
            "file:///tmp/%z2",
            "file:///tmp/a#range",
            "https://example.test/a",
        ] {
            assert!(uri_path(invalid).is_err());
        }
        Ok(())
    }
}
