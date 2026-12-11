use std::io;

use serde_json::Value;

use super::super::workspace;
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

pub(super) fn text_edits<'a>(
    reply: &'a Value,
    version: impl Fn(&str) -> Option<i64>,
    active: &dyn Fn() -> bool,
) -> io::Result<Vec<TextEdit<'a>>> {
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
                append_edits(&mut result, uri, edits, active)?;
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
                append_edits(&mut result, uri, &file["edits"], active)?;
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
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    for edit in edits
        .as_array()
        .ok_or_else(|| error("Invalid document edits"))?
    {
        workspace::check_active(active)?;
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
                text_edits(&reply, |_| Some(2), &|| true)?,
                [TextEdit {
                    uri,
                    range: &range,
                    new_text: "restart"
                }]
            );
        }
        assert!(text_edits(&Value::Null, |_| None, &|| true)?.is_empty());
        for actual in [Some(1), None] {
            assert!(text_edits(&versioned(json!(2)), |_| actual, &|| true).is_err());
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
            assert!(text_edits(&mixed, |_| None, &|| true).is_err());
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

    #[test]
    fn shortcut_selects_the_only_enabled_granted_rename_and_rejects_ambiguity() -> io::Result<()> {
        use super::super::unique_rename;
        use ardent_core::actions::{ActionId, WorkspaceActionOffer};

        let offer = |id: &str, enabled| WorkspaceActionOffer {
            id: ActionId::Workspace(id.into()),
            node_path: "file.rs#method".into(),
            granted_by: vec!["shared.method".into()],
            arguments: vec![],
            result: String::new(),
            enabled,
        };
        let eligible = |id: &str| ["plugin.first", "plugin.second"].contains(&id);
        let first = offer("plugin.first", false);
        let second = offer("plugin.second", true);
        let other = offer("unrelated.rename", true);
        assert_eq!(
            unique_rename(vec![first.clone(), other.clone(), second.clone()], eligible)?,
            second
        );
        assert!(unique_rename(vec![first, other], eligible).is_err());
        assert!(
            unique_rename(vec![offer("plugin.first", true), second], eligible)
                .expect_err("ambiguous shortcut")
                .to_string()
                .contains("More than one")
        );
        Ok(())
    }

    #[test]
    fn rename_registration_matches_inherited_grants_and_parent_tags()
    -> Result<(), Box<dyn std::error::Error>> {
        use super::super::granted_rename;
        use ardent_core::config::Config;
        use ardent_core::outline::Outline;
        use ardent_format::LanguageCommand;
        let definitions = Config::from_yaml(
            "schema: 1\ntag-definitions:\n  owner: {actions: [[workspace, plugin.rename]]}\n  method: {tags: [owner]}\n  container: {}\n  implementation: {tags: [container]}\n",
        )?.tag_definitions;
        let command = LanguageCommand {
            id: "plugin.rename".into(),
            prototype: "lsp.rename".into(),
            title: "Rename".into(),
            target: "identifier".into(),
            parameters: Vec::new(),
            owner_types: vec!["owner".into()],
            parent_types: vec!["container".into()],
        };
        let grants = definitions.action_declarations("method", &[])?;
        let mut outline = Outline::build("demo", "a.rs", &[], &[]);
        let parent = &mut outline.nodes[0];
        parent.type_tag = "implementation".into();
        assert!(granted_rename(
            &command,
            &grants,
            Some(parent),
            &[],
            &definitions
        ));
        parent.type_tag = "system.node".into();
        assert!(!granted_rename(
            &command,
            &grants,
            Some(parent),
            &[],
            &definitions
        ));
        assert!(granted_rename(
            &command,
            &grants,
            Some(parent),
            &["implementation".into()],
            &definitions
        ));
        assert!(!granted_rename(
            &command,
            &[],
            Some(parent),
            &["implementation".into()],
            &definitions
        ));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn document_sync_sends_only_negotiated_notifications_and_versions() -> io::Result<()> {
        use super::super::{Documents, Session};
        use std::{fs, os::unix::fs::PermissionsExt};

        let dir = tempfile::tempdir()?;
        let executable = dir.path().join("sync-server");
        let script = r#"#!/usr/bin/env python3
import json, sys
from pathlib import Path

def read():
    length = int(sys.stdin.buffer.readline().partition(b":")[2])
    assert sys.stdin.buffer.readline() == b"\r\n"
    return json.loads(sys.stdin.buffer.read(length))

def reply(request, value):
    body = json.dumps({"jsonrpc":"2.0","id":request["id"],"result":value}).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()

init = read()
reply(init, {"capabilities":json.loads(Path(__file__).with_suffix(".json").read_text())})
assert read()["method"] == "initialized"
methods = []
while True:
    message = read()
    if message["method"] == "test/notifications":
        reply(message, methods)
        break
    methods.append(message["method"].split("/")[1])
"#;
        fs::write(&executable, script)?;
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700))?;
        let uri = "file:///test.rs";
        for (capabilities, expected) in [
            (json!({}), vec![]),
            (json!({"textDocumentSync":0}), vec![]),
            (
                json!({"textDocumentSync":{"openClose":false,"change":0}}),
                vec![],
            ),
            (
                json!({"textDocumentSync":{"openClose":true,"change":0}}),
                vec!["didOpen", "didClose", "didOpen", "didClose"],
            ),
            (
                json!({"textDocumentSync":1}),
                vec!["didOpen", "didChange", "didClose"],
            ),
            (
                json!({"textDocumentSync":2}),
                vec!["didOpen", "didChange", "didClose"],
            ),
        ] {
            fs::write(executable.with_extension("json"), capabilities.to_string())?;
            let mut docs = Documents {
                session: Session::start(&executable, dir.path(), &|| true, Default::default())?,
                open: Default::default(),
                input_revision: String::new(),
                used_index: false,
            };
            let overlays = !expected.is_empty();
            assert_eq!(
                docs.sync(uri, "rust", "old", &|| true)?,
                overlays.then_some(1)
            );
            assert_eq!(
                docs.sync_overlay(uri, "rust", "new", &|| true).is_ok(),
                overlays
            );
            assert_eq!(docs.open.get(uri).map(|d| d.version), overlays.then_some(2));
            docs.close_other_documents("file:///other.rs", &|| true)?;
            assert_eq!(
                docs.session
                    .request("test/notifications", json!({}), &|| true)?,
                json!(expected)
            );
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
unavailable = [{"kind":"refactor.inline", "title":"Inline", "disabled":{"reason":"No variable"}}] if init["params"]["capabilities"]["textDocument"]["codeAction"].get("disabledSupport") else []
for column, offers in [(2,[{"command":"server.refactor","title":"Extract"}] + unavailable),(4,[])]:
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
        let root = dir.path().join("project");
        fs::create_dir(&root)?;
        let settings_file = dir.path().join("config.yaml");
        fs::write(
            &settings_file,
            format!(
                "schema: 1\nlanguage-servers:\n  rust:\n    executable: {}\n",
                executable.display()
            ),
        )?;
        let mut target = Target {
            file: "lib.rs".into(),
            server: Ok(Server {
                package: "rust".into(),
                settings_file: Some(settings_file),
                input_files: vec!["*.rs".into()],
                connections: Connections::default(),
                root,
                executable,
                language: "rust".into(),
            }),
            renames: vec![],
            selection: 4..5,
        };
        let text = "🌳x y\né🌳".as_bytes();
        assert_eq!(
            target.refactorings(text, &|| true)?,
            ["Extract", "Inline (No variable)"]
        );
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
