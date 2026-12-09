use std::cell::RefCell;
use std::io;
use std::sync::{Arc, mpsc};

use KeyCode::{Char, Down, Enter, Right};
use ardent_core::actions::{ArgumentEditor, NodeEditDeclaration, PrimaryAction};
use ardent_core::outline::ScannedNode;
use ardent_core::properties::{EditKind, Property};
use ardent_core::tags::FormatTag;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::render::{Paging, snapshot};
use crate::tests::{add_edit_action, files, scanned_document};
use crate::{Browser, Document, Screen};

fn body_target(doc: &mut Document, node: usize, original: &str) {
    let key = "system.node.content";
    let rows = Arc::make_mut(&mut doc.properties).entry(node).or_default();
    let row = rows.len();
    rows.push(Property {
        name: "content".into(),
        value: original.trim().into(),
        inline: false,
    });
    doc.declarations.insert((node, row), key.into());
    doc.edits.insert(
        (node, row),
        ardent_core::properties::EditTarget {
            kind: EditKind::Source {
                revision: doc.action_revision.clone(),
                editor: ArgumentEditor::Multiline,
            },
            file: doc.outline.nodes[0].label.clone(),
            node: doc.outline.nodes[node].path.clone(),
            plugin: doc.outline.nodes[node]
                .type_tag
                .split('.')
                .next()
                .expect("namespace")
                .into(),
            entry: String::new(),
            field: key.into(),
            row_name: key.into(),
            original: original.into(),
        },
    );
    add_edit_action(doc, node, "@set-property system.node.content");
}

fn document(name: &str) -> Document {
    let source = format!("{name}: u32 {{}}");
    let child = |kind: &str, label: &str, range| ScannedNode {
        kind: kind.into(),
        label: label.into(),
        declared_name: true,
        range,
        label_ranges: Vec::new(),
        children: Vec::new(),
    };
    let body = source.len() - 1;
    let mut doc = scanned_document(
        "sample",
        "src/#test.txt",
        source.clone(),
        &[
            child("param", name, 0..name.len() + 5),
            child("block", "body", body - 1..source.len()),
        ],
    );
    let schema = |action| FormatTag {
        format_plugin: Some("example-package".into()),
        edit_action: action,
        ..FormatTag::default()
    };
    let mut file = schema(None);
    file.children = vec!["body".into()];
    doc.tag_definitions.extend_format_metadata(
        [
            ("sample.file".into(), file),
            (
                "sample.param".into(),
                schema(Some(NodeEditDeclaration {
                    action: PrimaryAction::SetProperty("system.root.name".into()),
                    editor: ArgumentEditor::SingleLine,
                })),
            ),
            (
                "sample.block".into(),
                schema(Some(NodeEditDeclaration {
                    action: PrimaryAction::SetProperty("system.node.content".into()),
                    editor: ArgumentEditor::Multiline,
                })),
            ),
        ]
        .into(),
    );
    body_target(&mut doc, 2, "");
    doc.hidden_empty_nodes.insert(2);
    for (node, type_tag) in [(0, "sample.file"), (1, "sample.param")] {
        Arc::make_mut(&mut doc.properties).insert(
            node,
            vec![Property {
                name: "type".into(),
                value: type_tag.into(),
                inline: false,
            }],
        );
        doc.declarations
            .insert((node, 0), "system.root.type".into());
    }
    let properties = Arc::make_mut(&mut doc.properties)
        .get_mut(&1)
        .expect("parameter properties");
    let row = properties.len();
    properties.push(Property {
        name: "name".into(),
        value: name.into(),
        inline: false,
    });
    doc.declarations.insert((1, row), "system.root.name".into());
    doc.edits.insert(
        (1, row),
        ardent_core::properties::EditTarget {
            kind: EditKind::Source {
                editor: ardent_core::actions::ArgumentEditor::SingleLine,
                revision: doc.action_revision.clone(),
            },
            file: "src/#test.txt".into(),
            node: doc.outline.nodes[1].path.clone(),
            plugin: "sample".into(),
            entry: String::new(),
            field: "name".into(),
            row_name: "system.root.name".into(),
            original: name.into(),
        },
    );
    add_edit_action(&mut doc, 0, "@set-property system.root.name");
    add_edit_action(&mut doc, 1, "@set-property system.root.name");
    doc.resolve_edit_actions();
    doc
}

#[test]
fn outline_edit_opens_only_the_declared_source_property() {
    let mut doc = document("self");
    let key = "sample.param.name";
    let set_action = |doc: &mut Document, value: &str| {
        Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("properties")[2]
            .value = value.into();
    };
    set_action(&mut doc, &format!("@set-property {key}"));
    // root.name is writable and has the same local name as the preferred property.
    assert!(doc.node_edit_target(1).is_none());
    let mut local_name = doc.edits[&(1, 1)].clone();
    local_name.row_name = key.into();
    local_name.original = "local value".into();
    doc.edits.insert((1, 3), local_name.clone());
    assert_eq!(doc.node_edit_target(1), Some(&local_name));
    set_action(&mut doc, "");
    assert!(doc.node_edit_target(1).is_none());
    set_action(&mut doc, &format!("@set-property {key}"));
    assert_eq!(doc.node_edit_action(0), Some(""));
    doc.edits.clear();
    doc.resolve_edit_actions();
    assert_eq!(doc.node_edit_action(1), Some(""));
    assert_eq!(doc.node_edit_target(1), None);
}

#[test]
fn primary_property_uses_its_declared_editor_only_from_the_outline() {
    let load = |_: &str| {
        let mut doc = document("x");
        doc.tag_definitions.extend_format_metadata(
            [(
                "sample.param".into(),
                FormatTag {
                    format_plugin: Some("example-package".into()),
                    edit_action: Some(NodeEditDeclaration {
                        action: PrimaryAction::SetProperty("system.root.name".into()),
                        editor: ArgumentEditor::Multiline,
                    }),
                    ..FormatTag::default()
                },
            )]
            .into(),
        );
        Ok(doc)
    };
    for from_inspector in [false, true] {
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(Down, 6, false, &load);
        if from_inspector {
            browser.key(Char('p'), 6, false, &load);
            browser.select_inspector_path(&["system.root.name"], &load);
        }
        browser.key(Char('e'), 6, false, &load);
        let draft = browser
            .property_cursor()
            .and_then(|c| c.draft.as_ref())
            .expect("name editor");
        assert_eq!(
            draft.multiline_name(),
            (!from_inspector).then_some("system.root.name")
        );
        if !from_inspector {
            browser.handle_key(
                KeyEvent::new(Enter, KeyModifiers::ALT),
                &Paging::default(),
                &load,
                |_, _, _| Err(io::Error::other("newline must not save")),
            );
            browser.key(Char('y'), 6, false, &load);
            assert!(browser.edit_key(Enter, |target, text, _| {
                assert!(matches!(target.kind, EditKind::Source { .. }));
                assert_eq!(text, "x\ny");
                Ok(mpsc::channel().1)
            }));
        }
    }
}

#[test]
fn outline_and_property_editor_rename_through_the_same_field_and_follow_its_result() {
    for from_properties in [false, true] {
        let name = RefCell::new("x".to_owned());
        let load = |_: &str| Ok(document(&name.borrow()));
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(Char('e'), 6, false, &load);
        assert!(browser.property_cursor().is_none());
        browser.key(Down, 6, false, &load);
        if from_properties {
            browser.key(Char('p'), 6, false, &load);
            browser.key(Down, 6, false, &load);
        }
        browser.key(Char('e'), 6, false, &load);
        browser.key(Char('q'), 6, false, &load);
        let rows = snapshot(&browser, 90, 24).0.join("\n");
        assert!(rows.contains("xq"), "{rows}");
        browser.handle_key(
            Enter.into(),
            &Paging::default(),
            &load,
            |target, text, _| {
                assert_eq!(target.original, "x");
                assert_eq!(target.file, "src/#test.txt");
                assert_eq!(target.field, "name");
                assert_eq!(target.row_name, "system.root.name");
                assert!(matches!(target.kind, EditKind::Source { .. }));
                assert_eq!(text, "xq");
                text.clone_into(&mut name.borrow_mut());
                let path = document(text).outline.nodes[1].path.clone();
                let (tx, rx) = mpsc::channel();
                tx.send(Ok(Some(path))).expect("save pending");
                Ok(rx)
            },
        );
        browser.refresh(files(None), &load);
        assert!(browser.poll_save(&load));
        if from_properties {
            let view = snapshot(&browser, 90, 24).0.join("\n");
            assert!(
                view.contains("xq properties") && view.contains("> ⚬ name: xq"),
                "{view}"
            );
        } else {
            assert!(browser.property_cursor().is_none());
        }
        assert!(
            matches!(browser.screen(), Some(Screen::Outline(page)) if page.document.outline.nodes[page.tree.selected].label == "xq")
        );
    }
}

fn select_fixed_body(browser: &mut Browser, load: &impl Fn(&str) -> io::Result<Document>) {
    browser.key(Char('p'), 6, false, load);
    browser.select_inspector_path(&["@children/sample.file"], load);
    browser.key(Right, 6, false, load);
    browser.key(Down, 6, false, load);
}

#[test]
fn hidden_child_row_opens_its_inspector_and_remains_read_only() {
    let display_name = std::cell::Cell::new("body");
    let load = |_: &str| {
        let mut doc = document("x");
        doc.names.insert(2, display_name.get().into());
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    select_fixed_body(&mut browser, &load);
    browser.key(Char('e'), 6, false, &load);
    assert!(!browser.typing());
    let rows = snapshot(&browser, 100, 30).0.join("\n");
    assert!(rows.contains(">   ▸ body"), "{rows}");
    browser.key(Char('p'), 6, false, &load);
    let inspected = snapshot(&browser, 100, 30).0.join("\n");
    assert!(inspected.contains("┌─body properties─"), "{inspected}");
    display_name.set("method body");
    browser.refresh(files(None), &load);
    assert!(
        snapshot(&browser, 80, 20)
            .0
            .join("\n")
            .contains("┌─method body properties─")
    );
    browser.key(KeyCode::Esc, 6, false, &load);
    assert!(
        snapshot(&browser, 100, 30)
            .0
            .join("\n")
            .contains(">   ▸ body")
    );
}

#[test]
fn losing_a_nested_property_cancels_its_pending_save() {
    check_nested_save_cancellation(&[Right, Down]);
    check_nested_save_cancellation(&[Char('p')]);
}

fn document_with_body_description() -> Document {
    use ardent_core::properties::EditTarget;
    let mut doc = document("x");
    Arc::make_mut(&mut doc.properties).insert(
        2,
        vec![Property {
            name: "description".into(),
            value: "old".into(),
            inline: false,
        }],
    );
    doc.declarations
        .insert((2, 0), "system.root.description".into());
    doc.edits.insert(
        (2, 0),
        EditTarget {
            kind: EditKind::Stored,
            file: "src/#test.txt".into(),
            node: doc.outline.nodes[2].path.clone(),
            plugin: "@tags".into(),
            entry: "original".into(),
            field: "system.root.description".into(),
            row_name: "system.root.description".into(),
            original: "old".into(),
        },
    );
    doc
}

#[test]
fn removing_a_fixed_child_discards_its_draft_before_returning_to_the_parent() {
    let present = std::cell::Cell::new(true);
    let load = |_: &str| {
        let mut doc = document_with_body_description();
        if !present.get() {
            doc.tag_definitions
                .extend_format_metadata([("sample.file".into(), FormatTag::default())].into());
        }
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    select_fixed_body(&mut browser, &load);
    for key in [Char('p'), Char('e'), Char('X')] {
        browser.key(key, 6, false, &load);
    }
    assert!(browser.typing());
    present.set(false);
    browser.refresh(files(None), &load);
    assert!(!browser.typing());
    assert!(
        browser
            .property_cursor()
            .expect("parent inspector")
            .inspections
            .is_empty()
    );
    assert!(
        snapshot(&browser, 100, 30)
            .0
            .join("\n")
            .contains("field is no longer available")
    );
}

fn check_nested_save_cancellation(open: &[KeyCode]) {
    let available = std::cell::Cell::new(true);
    let load = |_: &str| {
        let mut doc = document_with_body_description();
        if !available.get() {
            doc.edits.remove(&(2, 0));
        }
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    select_fixed_body(&mut browser, &load);
    for key in open.iter().copied().chain([Char('e')]) {
        browser.key(key, 6, false, &load);
    }
    assert!(browser.typing());
    let mut lifetime = std::sync::Weak::new();
    let (send, receive) = mpsc::channel();
    browser.handle_key(
        Enter.into(),
        &Paging::default(),
        &load,
        |target, _, active| {
            assert_eq!(target.node, document("x").outline.nodes[2].path);
            lifetime = active;
            Ok(receive)
        },
    );
    browser.refresh(files(None), &load);
    assert!(lifetime.upgrade().is_some());
    available.set(false);
    browser.refresh(files(None), &load);
    assert!(lifetime.upgrade().is_none());
    assert!(send.send(Ok(None)).is_err());
    assert!(!browser.typing());
    assert!(
        snapshot(&browser, 100, 30)
            .0
            .join("\n")
            .contains("field is no longer available")
    );
}

#[test]
fn edit_body_contents_in_the_outline_and_return_to_the_body() {
    let load = |_: &str| {
        let mut doc = document("x");
        doc.hidden_empty_nodes.clear();
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    for key in [Down, Down, Char('e')] {
        browser.key(key, 6, false, &load);
    }
    let rows = snapshot(&browser, 100, 30).0.join("\n");
    assert!(rows.contains("content"), "{rows}");
    browser.key(Char('q'), 6, false, &load);
    browser.handle_key(
        KeyEvent::new(Enter, KeyModifiers::ALT),
        &Paging::default(),
        &load,
        |_, _, _| Err(io::Error::other("unexpected save")),
    );
    browser.key(Char('x'), 6, false, &load);
    browser.handle_key(
        Enter.into(),
        &Paging::default(),
        &load,
        |target, text, _| {
            assert_eq!(target.node, document("x").outline.nodes[2].path);
            assert_eq!(target.original, "");
            assert_eq!(target.plugin, "example-package");
            assert_eq!(text, "q\nx");
            let (tx, rx) = mpsc::channel();
            tx.send(Ok(Some(target.node.clone())))
                .expect("pending save");
            Ok(rx)
        },
    );
    assert!(browser.poll_save(&load));
    assert!(!browser.typing());
    assert!(matches!(browser.screen(), Some(Screen::Outline(page)) if page.tree.selected == 2));
    assert!(browser.property_cursor().is_none());
}

#[test]
fn inherited_and_explicit_name_edits_are_inspectable_tag_properties() {
    let load = |_: &str| Ok(document("x"));
    for node in 0..=1 {
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        if node == 1 {
            browser.key(Down, 6, false, &load);
        }
        for key in [Char('p'), Char('t')] {
            browser.key(key, 6, false, &load);
        }
        let selected = "> ⚬ edit-action: @set-property name";
        for _ in 0..15 {
            if snapshot(&browser, 100, 40)
                .0
                .iter()
                .any(|row| row.contains(selected))
            {
                break;
            }
            browser.key(Down, 6, false, &load);
        }
        let rows = snapshot(&browser, 100, 40).0.join("\n");
        assert!(rows.contains(selected), "{rows}");
        browser.key(Char('p'), 6, false, &load);
        let rows = snapshot(&browser, 100, 40).0.join("\n");
        assert!(
            rows.contains("⁘system.node.edit-action properties"),
            "{rows}"
        );
    }
}

#[test]
fn rust_body_draft_uses_relative_text_and_submits_the_reviewed_source_layout() {
    let source = "    fn read() {\r\n        first();\r\n    }";
    let start = source.find('{').expect("opening brace");
    let edit = start + 1..source.len() - 1;
    let load = |_: &str| {
        let mut doc = scanned_document(
            "rust",
            "lib.rs",
            source.into(),
            &[ScannedNode {
                kind: "body".into(),
                label: "body".into(),
                declared_name: true,
                range: start..source.len(),
                label_ranges: vec![],
                children: vec![],
            }],
        );
        doc.tag_definitions.extend_format_metadata(
            [(
                "rust.body".into(),
                FormatTag {
                    format_plugin: Some("rust".into()),
                    edit_action: Some(NodeEditDeclaration {
                        action: PrimaryAction::SetProperty("system.node.content".into()),
                        editor: ArgumentEditor::Multiline,
                    }),
                    ..Default::default()
                },
            )]
            .into(),
        );
        body_target(&mut doc, 1, &source[edit.clone()]);
        doc.resolve_edit_actions();
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.property_editor = ardent_core::config::PropertyEditor::Standard;
    browser.enter(&load);
    browser.key(Down, 6, false, &load);
    browser.key(Char('e'), 6, false, &load);
    let draft = browser
        .property_cursor()
        .and_then(|c| c.draft.as_ref())
        .expect("body draft");
    assert_eq!(draft.text, "first();");
    assert_eq!(draft.caret, draft.text.len());
    browser.handle_key(
        KeyEvent::new(Enter, KeyModifiers::ALT),
        &Paging::default(),
        &load,
        |_, _, _| Err(io::Error::other("unexpected save")),
    );
    for c in "second();".chars() {
        browser.key(Char(c), 6, false, &load);
    }
    assert!(browser.edit_key(Enter, |target, text, _| {
        assert_eq!(target.original, &source[edit]);
        assert_eq!(text, "\r\n        first();\r\n        second();\r\n    ");
        Ok(mpsc::channel().1)
    }));
}
