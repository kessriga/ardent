use std::io;

use serde_json::Value;

use super::error;

pub(super) fn refactoring_titles(response: &Value) -> io::Result<Vec<String>> {
    if response.is_null() {
        return Ok(Vec::new());
    }
    let actions = response
        .as_array()
        .ok_or_else(|| error("Invalid code-action response"))?;
    Ok(actions
        .iter()
        .filter(|item| {
            item["kind"]
                .as_str()
                .is_none_or(|k| k == "refactor" || k.starts_with("refactor."))
        })
        .filter_map(|item| {
            let title = item["title"].as_str()?;
            Some(
                match item.pointer("/disabled/reason").and_then(Value::as_str) {
                    Some(reason) => format!("{title} ({reason})"),
                    None => title.to_owned(),
                },
            )
        })
        .collect())
}

#[derive(Debug, PartialEq)]
pub(super) struct TextEdit<'a> {
    pub uri: &'a str,
    pub range: &'a Value,
    pub new_text: &'a str,
}

pub(super) fn text_edits(
    reply: &Value,
    version: impl Fn(&str) -> Option<i64>,
) -> io::Result<Vec<TextEdit<'_>>> {
    if reply.is_null() {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    match (reply.get("changes"), reply.get("documentChanges")) {
        (Some(files), None) => {
            for (uri, edits) in files
                .as_object()
                .ok_or_else(|| error("Invalid workspace edit"))?
            {
                append_edits(&mut result, uri, edits)?;
            }
        }
        (None, Some(files)) => {
            for file in files
                .as_array()
                .ok_or_else(|| error("Invalid document changes"))?
            {
                if file.get("kind").is_some() {
                    return Err(error("Unsupported workspace file operation"));
                }
                let document = &file["textDocument"];
                let uri = document["uri"]
                    .as_str()
                    .ok_or_else(|| error("Missing document URI"))?;
                match document.get("version") {
                    Some(Value::Null) => (),
                    Some(n) if n.as_i64().is_some_and(|v| version(uri) == Some(v)) => (),
                    _ => {
                        return Err(error(format!(
                            "Stale or unknown document version for {uri}"
                        )));
                    }
                }
                append_edits(&mut result, uri, &file["edits"])?;
            }
        }
        _ => return Err(error("No supported workspace edit to review")),
    }
    Ok(result)
}

fn append_edits<'a>(
    result: &mut Vec<TextEdit<'a>>,
    uri: &'a str,
    edits: &'a Value,
) -> io::Result<()> {
    for edit in edits
        .as_array()
        .ok_or_else(|| error("Invalid document edits"))?
    {
        result.push(TextEdit {
            uri,
            range: edit
                .get("range")
                .ok_or_else(|| error("Missing replacement range"))?,
            new_text: edit["newText"]
                .as_str()
                .ok_or_else(|| error("Missing replacement text"))?,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn plain_closed_and_versioned_documents_describe_the_same_replacements() -> io::Result<()> {
        let uri = "file:///src/engine.rs";
        let range = json!({"start":{"line":2,"character":6},"end":{"line":2,"character":11}});
        let edit = json!({"range":range,"newText":"restart"});
        let plain = json!({"changes":{uri:[edit]}});
        let versioned = |v| json!({"documentChanges":[{"textDocument":{"uri":uri,"version":v},"edits":[edit]}]});
        for reply in [plain, versioned(Value::Null), versioned(json!(2))] {
            assert_eq!(
                text_edits(&reply, |_| Some(2))?,
                [TextEdit {
                    uri,
                    range: &range,
                    new_text: "restart"
                }]
            );
        }
        assert!(text_edits(&Value::Null, |_| None)?.is_empty());
        for actual in [Some(1), None] {
            assert!(text_edits(&versioned(json!(2)), |_| actual).is_err());
        }
        Ok(())
    }

    #[test]
    fn rejects_the_whole_reply_if_any_file_requires_an_unsupported_operation() {
        let document = json!({"textDocument":{"uri":"file:///a.rs","version":null},
            "edits":[{"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}},"newText":"n"}]});
        for operation in ["create", "rename", "delete"] {
            let mixed =
                json!({"documentChanges":[document,{"kind":operation,"uri":"file:///b.rs"}]});
            assert!(text_edits(&mixed, |_| None).is_err());
        }
    }

    #[test]
    fn extracts_only_titles_and_disabled_reasons_from_refactorings() -> io::Result<()> {
        let reply = json!([
            {"title":"Extract","kind":"refactor.extract","edit":{"changes":{}}},
            {"title":"Inline","kind":"refactor.inline","disabled":{"reason":"No variable"}},
            {"title":"Legacy command","command":"server.command"},
            {"title":"Fix import","kind":"quickfix"}
        ]);
        assert_eq!(
            refactoring_titles(&reply)?,
            ["Extract", "Inline (No variable)", "Legacy command"]
        );
        for empty in [Value::Null, json!([])] {
            assert!(refactoring_titles(&empty)?.is_empty());
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn discovery_uses_the_selected_range_and_never_executes_a_returned_command() -> io::Result<()> {
        use super::super::{Connections, Server, Target};
        use std::{fs, os::unix::fs::PermissionsExt};

        let dir = tempfile::tempdir()?;
        let executable = dir.path().join("range-server");
        let script = r#"#!/usr/bin/env python3
import json, sys

def read():
    length = int(sys.stdin.buffer.readline().partition(b":")[2])
    assert sys.stdin.buffer.readline() == b"\r\n"
    return json.loads(sys.stdin.buffer.read(length))

def reply(request, value):
    body = json.dumps({"jsonrpc":"2.0","id":request["id"],"result":value}).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()

init = read()
assert init["method"] == "initialize"
reply(init, {"capabilities":{"codeActionProvider":True,"positionEncoding":"utf-16","textDocumentSync":{"openClose":True,"change":2}}})
assert read()["method"] == "initialized"
assert read()["method"] == "textDocument/didOpen"
for column, offers in [(2,[{"command":"server.refactor","title":"Extract"}]),(4,[])]:
    request = read()
    assert request["method"] == "textDocument/codeAction"
    assert request["params"]["context"]["only"] == ["refactor"]
    assert request["params"]["range"] == {"start":{"line":0,"character":column},"end":{"line":0,"character":column+1}}
    reply(request, offers)
change = read()
assert change["method"] == "textDocument/didChange"
assert change["params"]["textDocument"]["version"] == 2
assert change["params"]["contentChanges"] == [{
    "range":{"start":{"line":0,"character":0},"end":{"line":1,"character":3}},"text":"更新"
}]
request = read()
assert request["method"] == "textDocument/codeAction"
assert request["params"]["range"] == {"start":{"line":0,"character":1},"end":{"line":0,"character":2}}
reply(request,[{"kind":"refactor.inline","title":"Inline"}])
"#;
        fs::write(&executable, script)?;
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700))?;
        let mut target = Target {
            file: "lib.rs".into(),
            server: Ok(Server {
                package: "rust".into(),
                connections: Connections::default(),
                root: dir.path().into(),
                executable,
                language: "rust".into(),
            }),
            rename: None,
            selection: 4..5,
        };
        let text = "🌳x y\né🌳".as_bytes();
        assert_eq!(target.refactorings(text, &|| true)?, ["Extract"]);
        target.selection = 6..7;
        assert!(target.refactorings(text, &|| true)?.is_empty());
        target.selection = 3..6;
        assert_eq!(
            target.refactorings("更新".as_bytes(), &|| true)?,
            ["Inline"]
        );
        Ok(())
    }
}
