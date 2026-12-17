use std::collections::{BTreeMap, btree_map::Entry};
use std::io;
use std::path::Path;

use ardent_core::actions::ReviewedMove;
use serde_json::Value;

use super::super::workspace;
use super::{error, ranges::ReplyRanges};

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

#[derive(Debug, Default)]
pub(super) struct DocumentChanges<'a> {
    documents: BTreeMap<String, DocumentEdits<'a>>,
    pub moves: Vec<ReviewedMove>,
}

#[derive(Debug)]
struct DocumentEdits<'a> {
    uri: String,
    edits: &'a [Value],
}

impl<'a> DocumentChanges<'a> {
    pub(super) fn edits(&self) -> impl Iterator<Item = io::Result<TextEdit<'_>>> {
        self.documents.values().flat_map(|doc| {
            doc.edits.iter().map(|edit| {
                Ok(TextEdit {
                    uri: &doc.uri,
                    range: edit
                        .get("range")
                        .ok_or_else(|| error("Missing replacement range"))?,
                    new_text: edit["newText"]
                        .as_str()
                        .ok_or_else(|| error("Missing replacement text"))?,
                })
            })
        })
    }

    fn document(&mut self, ranges: &ReplyRanges, uri: &str, edits: &'a Value) -> io::Result<&str> {
        let mut file = ranges.file(uri)?;
        // Moves have disjoint endpoints. Each current path maps back to at most one original document.
        for movement in &self.moves {
            if Path::new(&file).starts_with(&movement.from) {
                return Err(error(format!(
                    "Text edit addresses a path already moved: {file}"
                )));
            }
            if let Some(tail) = file.strip_prefix(&movement.to)
                && (tail.is_empty() || tail.starts_with('/'))
            {
                file = format!("{}{tail}", movement.from);
                break;
            }
        }
        let edits = edits
            .as_array()
            .ok_or_else(|| error("Invalid document edits"))?;
        let original_uri = ranges.uri(&file)?;
        let entry = self.documents.entry(file);
        match entry {
            Entry::Occupied(entry) => Err(error(format!(
                "Repeated text document edits may use different revisions of {}",
                entry.key()
            ))),
            Entry::Vacant(entry) => Ok(&entry
                .insert(DocumentEdits {
                    uri: original_uri,
                    edits,
                })
                .uri),
        }
    }

    fn resource_move(&mut self, ranges: &ReplyRanges, operation: &Value) -> io::Result<()> {
        if operation["kind"] != "rename" {
            return Err(error("Unsupported workspace file operation"));
        }
        if operation.get("textDocument").is_some() || operation.get("edits").is_some() {
            return Err(error("Ambiguous workspace file operation"));
        }
        if let Some(options) = operation.get("options") {
            let options = options
                .as_object()
                .ok_or_else(|| error("Invalid move options"))?;
            for key in ["overwrite", "ignoreIfExists"] {
                if options.get(key).is_some_and(|value| !value.is_boolean()) {
                    return Err(error("Invalid move options"));
                }
            }
        }
        let from = ranges.file(
            operation["oldUri"]
                .as_str()
                .ok_or_else(|| error("Missing move source URI"))?,
        )?;
        let to = ranges.file(
            operation["newUri"]
                .as_str()
                .ok_or_else(|| error("Missing move destination URI"))?,
        )?;
        let source = Path::new(&from);
        let destination = Path::new(&to);
        if source.file_name().is_none()
            || destination.file_name().is_none()
            || source == destination
            || source.parent() != destination.parent()
        {
            return Err(error("Invalid sibling move endpoints"));
        }
        for previous in &self.moves {
            for earlier in [Path::new(&previous.from), Path::new(&previous.to)] {
                if [source, destination]
                    .iter()
                    .any(|path| path.starts_with(earlier) || earlier.starts_with(path))
                {
                    return Err(error("Overlapping workspace file moves"));
                }
            }
        }
        if self
            .documents
            .keys()
            .any(|file| Path::new(file).starts_with(destination))
        {
            return Err(error(
                "A move would replace a document edited earlier in the response",
            ));
        }
        self.moves.push(ReviewedMove { from, to });
        Ok(())
    }
}

pub(super) fn document_changes<'a>(
    reply: &'a Value,
    ranges: &ReplyRanges,
    version: impl Fn(&str) -> Option<i64>,
    active: &dyn Fn() -> bool,
) -> io::Result<DocumentChanges<'a>> {
    let mut result = DocumentChanges::default();
    if reply.is_null() {
        return Ok(result);
    }
    match (reply.get("changes"), reply.get("documentChanges")) {
        (Some(files), None) => {
            for (uri, edits) in files
                .as_object()
                .ok_or_else(|| error("Invalid workspace edit"))?
            {
                workspace::check_active(active)?;
                result.document(ranges, uri, edits)?;
            }
        }
        (None, Some(files)) => {
            for file in files
                .as_array()
                .ok_or_else(|| error("Invalid document changes"))?
            {
                workspace::check_active(active)?;
                if file.get("kind").is_some() {
                    result.resource_move(ranges, file)?;
                    continue;
                }
                if file.get("oldUri").is_some() || file.get("newUri").is_some() {
                    return Err(error("Missing move kind"));
                }
                let document = &file["textDocument"];
                let uri = document["uri"]
                    .as_str()
                    .ok_or_else(|| error("Missing document URI"))?;
                let original = result.document(ranges, uri, &file["edits"])?;
                match document.get("version") {
                    Some(Value::Null) => (),
                    Some(n) if n.as_i64().is_some_and(|v| version(original) == Some(v)) => (),
                    _ => {
                        return Err(error(format!(
                            "Stale or unknown document version for {uri}"
                        )));
                    }
                }
            }
        }
        _ => return Err(error("No supported workspace edit to review")),
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn test_ranges() -> io::Result<ReplyRanges> {
        ReplyRanges::new(&std::env::temp_dir(), super::super::Encoding::Utf16)
    }

    fn change(uri: &str, version: Value) -> Value {
        json!({"textDocument":{"uri":uri,"version":version},"edits":[{
            "range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}},
            "newText":"N"
        }]})
    }

    #[test]
    fn plain_closed_and_versioned_documents_describe_the_same_replacements() -> io::Result<()> {
        let ranges = test_ranges()?;
        let uri = ranges.uri("src/engine.rs")?;
        let doc = change(&uri, Value::Null);
        let plain = json!({"changes":{&uri:&doc["edits"]}});
        let versioned = |v| json!({"documentChanges":[change(&uri,v)]});
        for reply in [plain, versioned(Value::Null), versioned(json!(2))] {
            let changes = document_changes(&reply, &ranges, |_| Some(2), &|| true)?;
            assert_eq!(
                changes.edits().collect::<io::Result<Vec<_>>>()?,
                [TextEdit {
                    uri: &uri,
                    range: &doc["edits"][0]["range"],
                    new_text: "N",
                }]
            );
        }
        assert!(
            document_changes(&Value::Null, &ranges, |_| None, &|| true)?
                .edits()
                .next()
                .is_none()
        );
        for actual in [Some(1), None] {
            assert!(document_changes(&versioned(json!(2)), &ranges, |_| actual, &|| true).is_err());
        }
        Ok(())
    }

    #[test]
    fn edits_interleaved_with_moves_use_each_original_document_and_version() -> io::Result<()> {
        let ranges = test_ranges()?;
        let old_file = ranges.uri("garden.rs")?;
        let new_file = ranges.uri("orchard.rs")?;
        let old_dir = ranges.uri("garden")?;
        let new_dir = ranges.uri("orchard")?;
        let early = ranges.uri("garden/early.rs")?;
        let original_child = ranges.uri("garden/late.rs")?;
        let moved_child = ranges.uri("orchard/late.rs")?;
        let unaffected = ranges.uri("gardenia.rs")?;
        let reply = json!({"documentChanges":[
            change(&early,Value::Null),
            {"kind":"rename","oldUri":old_file,"newUri":new_file},
            change(&unaffected,Value::Null), change(&new_file, json!(3)),
            {"kind":"rename","oldUri":old_dir,"newUri":new_dir},
            change(&moved_child,json!(4))
        ]});
        let changes = document_changes(
            &reply,
            &ranges,
            |uri| {
                if uri == old_file {
                    Some(3)
                } else if uri == original_child {
                    Some(4)
                } else {
                    None
                }
            },
            &|| true,
        )?;
        assert_eq!(
            changes.moves,
            [
                ReviewedMove {
                    from: "garden.rs".into(),
                    to: "orchard.rs".into()
                },
                ReviewedMove {
                    from: "garden".into(),
                    to: "orchard".into()
                },
            ]
        );
        let edits = ranges.resolve(
            changes.edits(),
            |file| match file {
                "garden.rs" | "garden/early.rs" | "garden/late.rs" | "gardenia.rs" => {
                    Ok(std::borrow::Cow::Borrowed(b"x"))
                }
                _ => Err(error(format!("unexpected source read: {file}"))),
            },
            &|| true,
        )?;
        assert_eq!(
            edits.iter().map(|e| e.file.as_str()).collect::<Vec<_>>(),
            [
                "garden.rs",
                "garden/early.rs",
                "garden/late.rs",
                "gardenia.rs"
            ]
        );
        assert!(edits.iter().all(|edit| edit.old == "x" && edit.new == "N"));
        Ok(())
    }

    #[test]
    fn rejects_conflicting_document_versions_and_ambiguous_moves() -> io::Result<()> {
        let ranges = test_ranges()?;
        let old = ranges.uri("old")?;
        let new = ranges.uri("new")?;
        let child = ranges.uri("old/child.rs")?;
        let new_child = ranges.uri("new/child.rs")?;
        let other = ranges.uri("other")?;
        let movement = json!({"kind":"rename","oldUri":old,"newUri":new});
        let before = change(&child, Value::Null);
        let after = change(&new_child, Value::Null);
        for sequence in [
            json!([before, before]),
            json!([before, movement, after]),
            json!([movement, before]),
            json!([after, movement]),
            json!([movement, movement]),
            json!([movement,{"kind":"rename","oldUri":new,"newUri":other}]),
            json!([movement,{"kind":"rename","oldUri":child,"newUri":new_child}]),
            json!([{"kind":"rename","oldUri":old,"newUri":old}]),
            json!([{"kind":"rename","oldUri":old}]),
            json!([{"kind":"rename","oldUri":null,"newUri":new}]),
            json!([{"kind":"rename","oldUri":old,"newUri":new,"options":{"overwrite":"yes"}}]),
            json!([{"kind":"rename","oldUri":old,"newUri":new,"edits":[]}]),
            json!([before,{"kind":"create","uri":new}]),
            json!([before,{"kind":"delete","uri":new}]),
        ] {
            let reply = json!({"documentChanges":sequence});
            assert!(
                document_changes(&reply, &ranges, |_| None, &|| true).is_err(),
                "{reply}"
            );
        }
        Ok(())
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
            destination_effects: Default::default(),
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
            import_keyword: None,
            move_engine: None,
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
        use super::super::{Documents, Indexing, Session};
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
                worker: Default::default(),
                session: Session::start(
                    &executable,
                    dir.path(),
                    Indexing::OnDemand,
                    &|| true,
                    Default::default(),
                )?,
                open: Default::default(),
                input_revision: Default::default(),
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
        use super::super::{Connections, Query, Server, Target};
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
sys.stdin.buffer.read()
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
                package_revision: "test".into(),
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
        let server = target.server.as_ref().expect("configured server");
        let retired = server.connected_at(Query::Discover, None, &|| true, |_, active| {
            assert!(active());
            server.connections.reconcile(&server.root, None);
            assert!(!active());
            Ok(())
        });
        assert_eq!(
            retired.expect_err("retired session").kind(),
            io::ErrorKind::Interrupted
        );
        Ok(())
    }
}
