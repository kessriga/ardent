use std::sync::{Arc, Mutex};
use std::time::Duration;

use ardent_core::actions::{Created, DraftRole, Initialization, PropertyBinding, SourceActions};
use ardent_core::outline::ScannedNode;
use crossterm::event::KeyCode::{self, Char, Down, Enter, Esc, Tab};
use crossterm::event::KeyEventKind;
use ratatui::style::Modifier;

use super::*;
use crate::render::snapshot;
use crate::tests::{files, scanned_document};
use ardent_core::structure;
use ardent_core::tags::ValueType;
use ardent_core::view::FieldValue;

struct Fixture {
    types: Vec<CreateSignature>,
    submissions: Arc<Mutex<Vec<Vec<String>>>>,
}

impl Fixture {
    fn create(
        &mut self,
        parent: &str,
        revision: &str,
        kind: &str,
        args: &[String],
    ) -> io::Result<Created> {
        assert_eq!(parent, "notes.md");
        assert_eq!(revision, "fixture:rust:before");
        self.submissions
            .lock()
            .expect("submissions")
            .push(args.to_vec());
        let name = args.first().map_or("new", String::as_str);
        Ok(Created {
            remapped: Default::default(),
            node_path: format!(
                "notes.md#{} {name}",
                kind.strip_prefix("rust.").expect("Rust type")
            ),
            refresh_error: (name == "retry").then(|| "initial refresh failed".into()),
        })
    }
}

impl SourceActions for Fixture {
    fn list(&mut self, _: &str, _: &str) -> io::Result<Vec<CreateSignature>> {
        Ok(self.types.clone())
    }

    fn preview(
        &mut self,
        parent: &str,
        revision: &str,
        request: &PreviewRequest,
        _: &dyn Fn() -> bool,
    ) -> io::Result<ActionPreview> {
        if request.verb == ActionId::MoveNode {
            let placement = SiblingPlacement::parse(&request.arguments)?;
            if placement.sibling.ends_with("#protected") {
                return Err(io::Error::other("unavailable sibling placement"));
            }
            return Ok(ActionPreview::Complete {
                notes: Vec::new(),
                moves: Vec::new(),
                replacements: Vec::new(),
                node_path: placement.sibling,
                digest: "candidate".into(),
            });
        }
        let offer = self
            .types
            .iter()
            .find(|s| request.arguments == [s.child_type.as_str()])
            .expect("listed");
        match offer
            .resolve_values(&request.initialization)
            .map_err(io::Error::other)?
        {
            Initialization::Outstanding(properties) => Ok(ActionPreview::Outstanding {
                scope: offer.scope(parent, revision)?,
                properties,
            }),
            Initialization::Complete(values) => {
                let values: Vec<_> = values.written().map(|(_, text)| text).collect();
                if values.first().is_some_and(|v| v.starts_with("duplicate")) {
                    return Err(io::Error::other(
                        "name already exists in this implementation",
                    ));
                }
                Ok(ActionPreview::Complete {
                    notes: Vec::new(),
                    moves: Vec::new(),
                    replacements: Vec::new(),
                    node_path: format!("notes.md#{}", values.join(" ")),
                    digest: "candidate".into(),
                })
            }
        }
    }

    fn execute_preview(
        &mut self,
        node: &str,
        revision: &str,
        request: &PreviewRequest,
        digest: &str,
    ) -> io::Result<Created> {
        assert_eq!(digest, "candidate");
        if request.verb == ActionId::MoveNode {
            let placement = SiblingPlacement::parse(&request.arguments)?;
            self.submissions.lock().expect("moves").push(vec![
                node.into(),
                placement.direction.as_str().into(),
                placement.sibling.clone(),
            ]);
            return Ok(Created {
                remapped: std::collections::BTreeMap::from([
                    (node.to_owned(), placement.sibling.clone()),
                    (placement.sibling.clone(), node.to_owned()),
                ]),
                node_path: placement.sibling,
                refresh_error: None,
            });
        }
        let values = request
            .initialization
            .iter()
            .map(|binding| binding.value.clone())
            .collect::<Vec<_>>();
        self.create(node, revision, &request.arguments[0], &values)
    }

    fn refresh(&mut self, node_path: &str) -> io::Result<()> {
        assert_eq!(node_path, "notes.md#fn retry");
        let mut calls = self.submissions.lock().expect("submissions");
        calls.push(vec!["refresh".into()]);
        if calls.len() == 2 {
            return Err(io::Error::other("refresh is busy"));
        }
        Ok(())
    }
}

fn signature(kind: &str, fields: &[(&str, bool)]) -> CreateSignature {
    CreateSignature {
        context: Default::default(),
        child_type: kind.into(),
        nodes: vec![],
        properties: fields
            .iter()
            .map(|(name, required)| DraftProperty {
                role: if *required {
                    DraftRole::RequiredInput((*name).into())
                } else {
                    DraftRole::OptionalInput((*name).into())
                },
                owner: ".".into(),
                declaration: format!("system.root.{name}"),
                value_type: ValueType::String,
                description: None,
                suggestion: None,
                default_value: None,
                constraint: None,
                allowed_values: None,
            })
            .collect(),
    }
}

fn document(name: Option<&str>) -> Document {
    let source = if name.is_some() { "after" } else { "before" };
    let children: Vec<_> = name
        .into_iter()
        .map(|label| ScannedNode {
            label: label.to_owned(),
            kind: "fn".into(),
            range: 0..source.len(),
            declared_name: false,
            label_ranges: vec![],
            children: vec![],
        })
        .collect();
    let mut doc = scanned_document("rust", "notes.md", source.into(), &children);
    doc.tag_definitions.extend_format_metadata(
        doc.outline
            .nodes
            .iter()
            .map(|node| (node.type_tag.clone(), Default::default()))
            .collect(),
    );
    doc
}

fn press(browser: &mut Browser, key: KeyCode, load: &impl Fn(&str) -> io::Result<Document>) {
    browser.key(key, 12, false, load);
    browser.finish_action(load);
}

#[test]
fn create_shortcut_requires_membership_even_when_the_host_offers_children() {
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[])],
        submissions: Default::default(),
    })));
    let load = |_: &str| Ok(scanned_document("rust", "notes.md", "before".into(), &[]));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('>'), &load);
    browser.wait_for_menu();
    assert!(browser.command_menu.is_none());
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("No commands available for this node")
    );
    press(&mut browser, Char('o'), &load);
    assert_eq!(
        browser.closed_draft_message.as_deref(),
        Some("Create command unavailable on this node")
    );
}

fn type_line(browser: &mut Browser, line: &str, load: &impl Fn(&str) -> io::Result<Document>) {
    for c in line.chars() {
        browser.key(Char(c), 12, false, load);
    }
    browser.wait_for_menu();
}

#[test]
fn message_bar_completes_and_previews_only_the_selected_child() {
    let mut browser = Browser::new(files(None));
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let mut field = signature("rust.fn", &[("name", true)]);
    field.properties[0].allowed_values = Some(vec![FieldValue::Text("ready for review".into())]);
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.mod", &[]), field],
        submissions: submissions.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    type_line(&mut browser, ":  >creat", &load);
    let before = snapshot(&browser, 110, 30).0;
    press(&mut browser, Enter, &load);
    assert_eq!(snapshot(&browser, 110, 30).0, before);
    assert!(browser.closed_draft_message.is_none());
    assert!(browser.bar_input().is_some() && browser.conversation.is_empty());
    press(&mut browser, Tab, &load);
    assert_eq!(
        browser.bar_input().expect("bar").values[0],
        "  >system.create"
    );
    type_line(&mut browser, " rust.f --name ready", &load);
    for _ in 0..13 {
        press(&mut browser, KeyCode::Left, &load);
    }
    let narrow = snapshot(&browser, 26, 9).0;
    assert!(narrow[7].contains("rust.fn"), "{narrow:?}");
    assert!(narrow[8].contains("rust.f"), "{narrow:?}");
    press(&mut browser, Tab, &load);
    assert_eq!(
        browser.bar_input().expect("bar").values[0],
        "  >system.create rust.fn --name ready"
    );
    press(&mut browser, KeyCode::End, &load);
    press(&mut browser, Tab, &load);
    assert_eq!(
        browser.bar_input().expect("bar").values[0],
        "  >system.create rust.fn --name \"ready for review\""
    );
    press(&mut browser, Enter, &load);
    let (rows, page) = snapshot(&browser, 110, 30);
    let review = rows.join("\n");
    assert!(
        review.contains("▸ 1 @create-node") && review.contains("Apply reviewed edit?"),
        "{review}"
    );
    assert!(
        !rows
            .last()
            .expect("status")
            .contains("Apply reviewed edit?")
    );
    press(&mut browser, Enter, &load);
    let (_, small) = snapshot(&browser, 14, 4);
    assert_eq!(small.page_height, 0);
    browser.dialog_key(Char('y').into(), &small, &load);
    assert!(browser.pending_action.is_none());
    let mut repeat = KeyEvent::from(Char('y'));
    repeat.kind = KeyEventKind::Repeat;
    assert!(browser.dialog_key(repeat, &page, &load));
    assert!(browser.pending_action.is_none());
    assert!(submissions.lock().expect("submissions").is_empty());
    press(&mut browser, Char('y'), &load);
    assert_eq!(
        submissions.lock().expect("submissions").as_slice(),
        &[vec![String::from("ready for review")]]
    );
}

#[test]
fn message_bar_completes_only_unused_creation_flags() {
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature(
            "rust.field",
            &[("name", true), ("declared-type", true)],
        )],
        submissions: Default::default(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    type_line(&mut browser, ":>create rust.field --name=count ", &load);
    press(&mut browser, Tab, &load);
    assert_eq!(
        browser.bar_input().expect("draft").values[0],
        ">create rust.field --name=count --declared-type"
    );
    press(&mut browser, Esc, &load);
    type_line(
        &mut browser,
        ":>create rust.field --nam count --declared-type u32",
        &load,
    );
    for _ in 0.." count --declared-type u32".len() {
        press(&mut browser, KeyCode::Left, &load);
    }
    press(&mut browser, Tab, &load);
    assert_eq!(
        browser.bar_input().expect("draft").values[0],
        ">create rust.field --name count --declared-type u32"
    );
    for existing in ["--name count", "--name=count"] {
        press(&mut browser, Esc, &load);
        type_line(
            &mut browser,
            &format!(":>create rust.field  {existing}"),
            &load,
        );
        for _ in 0..=existing.len() {
            press(&mut browser, KeyCode::Left, &load);
        }
        press(&mut browser, Tab, &load);
        assert_eq!(
            browser.bar_input().expect("draft").values[0],
            format!(">create rust.field --declared-type {existing}")
        );
    }
}

#[test]
fn message_bar_completes_each_side_of_a_joined_creation_flag() {
    let mut browser = Browser::new(files(None));
    let mut offer = signature("rust.field", &[("name", true), ("declared-type", true)]);
    offer.properties[0].allowed_values = Some(vec![FieldValue::Text("ready for review".into())]);
    let submissions = Arc::new(Mutex::new(Vec::new()));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![offer],
        submissions: submissions.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    for (flag, completed) in [
        ("--na=ready", "--name=\"ready for review\""),
        ("--na=\"ready\"", "--name=\"ready for review\""),
        ("--na=", "--name=\"ready for review\""),
        ("\"--na=ready\"", "\"--name=ready for review\""),
        ("\"--na=\"", "\"--name=ready for review\""),
        ("\"--na\"=\"ready\"", "--name=\"ready for review\""),
    ] {
        type_line(
            &mut browser,
            &format!(":>create rust.field {flag} --declared-type u32"),
            &load,
        );
        let (_, value) = flag.split_once('=').expect("assignment");
        for _ in 0..format!("={value} --declared-type u32").chars().count() {
            press(&mut browser, KeyCode::Left, &load);
        }
        press(&mut browser, Tab, &load);
        let (name, _) = completed.split_once('=').expect("completed assignment");
        assert_eq!(
            browser.bar_input().expect("draft").values[0],
            format!(">create rust.field {name}={value} --declared-type u32")
        );
        press(&mut browser, KeyCode::Right, &load);
        press(&mut browser, Tab, &load);
        assert_eq!(
            browser.bar_input().expect("draft").values[0],
            format!(">create rust.field {completed} --declared-type u32")
        );
        press(&mut browser, Esc, &load);
    }
    assert!(submissions.lock().expect("submissions").is_empty());
}

#[test]
fn message_bar_preserves_bad_arguments_and_collects_missing_ones() {
    let mut browser = Browser::new(files(None));
    let submissions = Arc::new(Mutex::new(Vec::new()));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![
            signature("rust.mod", &[]),
            signature("rust.fn", &[("name", true)]),
        ],
        submissions: submissions.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    for line in [
        "why?",
        ">",
        ">creatx",
        ">create rust.struct",
        ">create rust.fn x y",
        ">create rust.fn \"x",
        ">create rust.fn --name duplicate",
    ] {
        type_line(&mut browser, &format!(":{line}"), &load);
        press(&mut browser, Enter, &load);
        browser.wait_for_menu();
        assert_eq!(browser.bar_input().expect(line).values[0], line);
        assert!(browser.closed_draft_message.is_some(), "{line}");
        press(&mut browser, Esc, &load);
    }
    for (line, prompt) in [
        (":>create", "rust.mod"),
        (":>create rust.fn", "⚬ name:"),
        (":>create rust.fn --name reset", "Apply reviewed edit?"),
    ] {
        type_line(&mut browser, line, &load);
        press(&mut browser, Enter, &load);
        let display = snapshot(&browser, 110, 30).0.join("\n");
        assert!(display.contains(prompt), "{display}");
        press(&mut browser, Esc, &load);
    }
    assert!(submissions.lock().expect("submissions").is_empty());
}

#[test]
fn refresh_preserves_the_highlight_and_shows_warnings_above_command_hints() {
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[]), signature("rust.mod", &[])],
        submissions: Default::default(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    browser.show_key_hints = true;
    type_line(&mut browser, ":>create ", &load);
    press(&mut browser, Down, &load);
    let mut list = files(None);
    list.messages.push("Watch failed".into());
    browser.refresh(list, &load);
    browser.wait_for_menu();
    let rows = snapshot(&browser, 26, 9).0.join("\n");
    assert!(rows.contains("Watch failed"), "{rows}");
    let screen = rows.lines().collect::<Vec<_>>();
    let input = screen
        .iter()
        .position(|line| line.contains(":>create"))
        .expect("input");
    assert!(screen[input - 1].contains("rust.mod"), "{rows}");
    press(&mut browser, Tab, &load);
    assert_eq!(
        browser.bar_input().expect("draft").values[0],
        ">create rust.mod"
    );
}

#[test]
fn refresh_or_escape_discards_a_deferred_command() {
    let mut browser = Browser::new(files(None));
    let host = Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("name", true)])],
        submissions: Default::default(),
    }));
    browser.actions = Some(host.clone());
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    let _busy = host.lock().expect("hold discovery");
    for c in ":>create rust.fn --name reset".chars() {
        browser.key(Char(c), 12, false, &load);
    }
    browser.key(Enter, 12, false, &load);
    assert!(browser.command_menu.is_some());
    browser.refresh(files(None), &load);
    assert!(browser.command_menu.is_some(), "unchanged selection");
    drop(_busy);
    browser.wait_for_menu();
    assert!(browser.pending_action.is_none());
    assert_eq!(
        browser.bar_input().expect("draft").values[0],
        ">create rust.fn --name reset"
    );
    let _busy = host.lock().expect("hold replacement lookup");
    browser.refresh(files(None), &load);
    browser.key(Enter, 12, false, &load);
    browser.refresh(files(None), &|_| Ok(document(Some("fn replacement"))));
    assert!(browser.command_menu.is_none());
    browser.key(Enter, 12, false, &load);
    assert!(
        browser
            .closed_draft_message
            .as_deref()
            .is_some_and(|s| s.contains("refresh"))
    );
    browser.key(Esc, 12, false, &load);
    for c in ":>".chars() {
        browser.key(Char(c), 12, false, &load);
    }
    browser.key(Esc, 12, false, &load);
    drop(_busy);
    type_line(&mut browser, ":new draft", &load);
    assert!(!browser.poll_menu());
    assert_eq!(browser.bar_input().expect("bar").values[0], "new draft");
    assert!(browser.pending_action.is_none());
}

#[test]
fn command_menu_starts_creation_on_the_original_parent() {
    let mut browser = Browser::new(files(None));
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let host = Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("name", true)])],
        submissions: submissions.clone(),
    }));
    browser.actions = Some(host.clone());
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    {
        let _busy = host.lock().expect("hold service during lookup");
        browser.key(Char('>'), 5, false, &load);
        assert!(
            snapshot(&browser, 100, 24)
                .0
                .join("\n")
                .contains("Loading commands")
        );
        browser.key(Esc, 5, false, &load);
        assert!(browser.command_menu.is_none());
        browser.key(Char('>'), 5, false, &load);
        browser.key(Char('c'), 5, false, &load);
    }
    browser.wait_for_menu();
    assert!(
        snapshot(&browser, 100, 24)
            .0
            .join("\n")
            .contains("Filter: c")
    );
    assert!(
        snapshot(&browser, 100, 24)
            .0
            .join("\n")
            .contains(">system.create")
    );
    press(&mut browser, Enter, &load);
    assert!(snapshot(&browser, 100, 24).0.join("\n").contains("⚬ name:"));
    assert!(submissions.lock().expect("submissions").is_empty());
    for key in [Char('x'), Enter, Char('y')] {
        press(&mut browser, key, &load);
    }
    assert_eq!(
        submissions.lock().expect("submissions").as_slice(),
        &[vec![String::from("x")]]
    );
}

#[test]
fn menu_creation_keeps_the_chosen_command_through_type_selection_and_review() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![
            signature("rust.mod", &[]),
            signature("rust.fn", &[("name", true)]),
        ],
        submissions: calls.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('>'), &load);
    browser.wait_for_menu();
    for key in [Enter, Down, Enter, Char('x'), Enter] {
        press(&mut browser, key, &load);
    }
    let review = snapshot(&browser, 110, 30).0.join("\n");
    assert!(review.contains("Apply reviewed edit?"), "{review}");
    assert!(calls.lock().expect("submissions").is_empty());
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!()
    };
    let draft = page.create.as_ref().expect("draft");
    assert_eq!(draft.request.arguments, ["rust.fn"]);
    assert!(draft.command.is_some());
    press(&mut browser, Char('y'), &load);
    assert_eq!(
        calls.lock().expect("submissions").as_slice(),
        &[vec![String::from("x")]]
    );
}

#[test]
fn name_correction_and_creation_run_through_outline_input() {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("name", true)])],
        submissions: submissions.clone(),
    })));
    let load = |_: &str| {
        let created = submissions
            .lock()
            .expect("submissions")
            .iter()
            .any(|args| args == &["q"]);
        Ok(document(created.then_some("fn q")))
    };
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('o'), &load);
    assert!(snapshot(&browser, 110, 30).0.join("\n").contains("⚬ name:"));
    for c in "duplicate".chars() {
        press(&mut browser, Char(c), &load);
    }
    press(&mut browser, Enter, &load);
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("name already exists")
    );
    press(&mut browser, Char('q'), &load);
    press(&mut browser, Enter, &load);
    assert!(submissions.lock().expect("submissions").is_empty());
    press(&mut browser, Char('y'), &load);
    assert_eq!(
        submissions.lock().expect("submissions").as_slice(),
        &[vec![String::from("q")]]
    );
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!("open file")
    };
    assert!(page.create.is_none());
    assert_eq!(
        page.document.outline.nodes[page.tree.selected].path,
        "notes.md#fn q"
    );
    assert!(page.tree.visible().any(|i| i == page.tree.selected));
    let (_, since) = browser
        .confirmation
        .as_ref()
        .expect("creation confirmation");
    let since = *since;
    browser.refresh(files(None), &load);
    assert!(!browser.expire_confirmation(since + Duration::from_millis(999)));
    assert_eq!(
        snapshot(&browser, 110, 30).0.last().expect("status"),
        "Created notes.md#fn q"
    );
    assert!(browser.expire_confirmation(since + Duration::from_secs(1)));
    assert_eq!(snapshot(&browser, 110, 30).0.last().expect("status"), "");
}

#[test]
fn contextual_validation_refocuses_the_invalid_field_for_replacement() {
    use ardent_core::view::FieldValue;
    let mut offer = signature("rust.field", &[("name", true), ("priority", true)]);
    offer.properties[1].value_type = ValueType::Integer;
    offer.properties[1].allowed_values = Some(vec![FieldValue::Integer(2)]);
    let mut arguments = Arguments {
        choices: Vec::new(),
        values: vec!["long_name".into(), "3".into()],
        focus: 0,
        caret: 9,
        selected: false,
    };
    assert!(arguments.submit(&offer.properties).is_err());
    assert_eq!(arguments.focus, 1);
    arguments.edit(Char('2'));
    let bindings = arguments
        .submit(&offer.properties)
        .expect("corrected priority");
    assert_eq!(bindings[1].value, "2");
}

#[test]
fn a_partial_preview_keeps_both_owners_and_allows_correction_before_confirmation() {
    let mut offer = signature(
        "rust.union",
        &[("name", true), ("name", true), ("declared-type", true)],
    );
    offer.properties[1].owner = "first-field".into();
    offer.properties[1].role = DraftRole::RequiredInput("field-name".into());
    offer.properties[2].owner = "first-field".into();
    offer.properties[2].declaration = "rust.field.declared-type".into();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![offer],
        submissions: calls.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('o'), &load);
    for c in "duplicate".chars() {
        press(&mut browser, Char(c), &load);
    }
    press(&mut browser, Enter, &load);
    let form = snapshot(&browser, 100, 24).0.join("\n");
    assert!(
        form.contains("first-field / field-name:") && form.contains("first-field / declared-type:")
    );
    assert!(
        form.contains("--field-name (system.root.name on first-field)")
            && form.contains("\nAlt+Enter newline"),
        "{form}"
    );
    for c in "byte".chars() {
        press(&mut browser, Char(c), &load);
    }
    press(&mut browser, Tab, &load);
    let form = snapshot(&browser, 110, 24).0.join("\n");
    assert!(
        form.contains("--declared-type (rust.field.declared-type on first-field)"),
        "{form}"
    );
    for c in "u8".chars() {
        press(&mut browser, Char(c), &load);
    }
    press(&mut browser, Enter, &load);
    assert!(
        snapshot(&browser, 100, 24)
            .0
            .join("\n")
            .contains("name already exists")
    );
    press(&mut browser, Char('U'), &load);
    press(&mut browser, Enter, &load);
    assert!(calls.lock().expect("submissions").is_empty());
    assert!(
        snapshot(&browser, 100, 24)
            .0
            .join("\n")
            .contains("Apply reviewed edit?")
    );
    press(&mut browser, Char('y'), &load);
    assert_eq!(calls.lock().expect("submissions")[0], ["U", "byte", "u8"]);
}

#[test]
fn choose_a_type_and_confirm_a_parameterless_request() {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![],
        submissions: submissions.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('o'), &load);
    assert!(
        !snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("child-type:")
    );
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![
            signature("rust.fn", &[("name", true)]),
            signature("rust.empty", &[]),
        ],
        submissions: submissions.clone(),
    })));
    press(&mut browser, Char('o'), &load);
    let picker = snapshot(&browser, 110, 30).0.join("\n");
    assert!(
        picker.contains("child-type: #rust.fn") && !picker.contains("┌─Child type"),
        "{picker}"
    );
    assert!(
        picker.contains(" #rust.empty ") && !picker.contains("> rust."),
        "{picker}"
    );
    let lines: Vec<_> = picker.lines().collect();
    let row = lines
        .iter()
        .position(|line| line.contains("child-type: #rust.fn"))
        .expect("type input");
    let column = |line: &str, value: &str| line.split_once(value).expect("type").0.chars().count();
    let value_column = column(lines[row], "#rust.fn");
    assert_eq!(column(lines[row + 1], "#rust.fn"), value_column);
    assert_eq!(column(lines[row + 2], "#rust.empty"), value_column);
    for key in [KeyCode::Left, Esc] {
        press(&mut browser, key, &load);
        assert!(
            !snapshot(&browser, 110, 30)
                .0
                .join("\n")
                .contains("child-type:")
        );
        press(&mut browser, Char('o'), &load);
    }
    for c in "#rust.em".chars() {
        press(&mut browser, Char(c), &load);
    }
    let filtered = snapshot(&browser, 110, 30).0.join("\n");
    assert!(
        filtered.contains("child-type: #rust.em") && filtered.contains(" #rust.empty "),
        "{filtered}"
    );
    assert!(!filtered.contains(" #rust.fn "), "{filtered}");
    for _ in "#rust.em".chars() {
        press(&mut browser, KeyCode::Backspace, &load);
    }
    for key in [Down, KeyCode::Up, Down] {
        press(&mut browser, key, &load);
    }
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("child-type: #rust.empty")
    );
    let narrow = snapshot(&browser, 16, 34).0.join("\n");
    assert!(narrow.contains("rust.empty"), "{narrow}");
    press(&mut browser, KeyCode::Right, &load);
    assert!(submissions.lock().expect("submissions").is_empty());
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("Apply reviewed edit?")
    );
    press(&mut browser, Char('y'), &load);
    assert_eq!(
        submissions.lock().expect("submissions").as_slice(),
        &[Vec::<String>::new()]
    );
}

#[test]
fn type_menu_scrolls_in_the_outline_and_leaves_field_typing_alone() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: (1..=16)
            .map(|i| signature(&format!("rust.kind{i}"), &[("name", true)]))
            .collect(),
        submissions: calls.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('o'), &load);
    for _ in 1..16 {
        press(&mut browser, Down, &load);
    }
    browser.dropdown_visible_rows = 3;
    for width in [36, 110] {
        let rows = snapshot(&browser, width, 26).0;
        let column = |label: &str| {
            rows.iter().find_map(|row| {
                row.split_once(label)
                    .map(|(before, _)| Line::from(before).width())
            })
        };
        assert!(
            rows.iter()
                .any(|row| row.contains("> └─child-type: #rust.kind16")),
            "{rows:?}"
        );
        assert_eq!(column("#rust.kind14"), column("#rust.kind16"), "{rows:?}");
        assert_eq!(column("#rust.kind13"), None);
    }
    press(&mut browser, Enter, &load);
    for c in "hjkl".chars() {
        press(&mut browser, Char(c), &load);
    }
    press(&mut browser, Enter, &load);
    for key in "ljjjl".chars() {
        press(&mut browser, Char(key), &load);
    }
    let ready = snapshot(&browser, 80, 24).0.join("\n");
    assert!(ready.contains("⚬ system.root.name: \"hjkl\""), "{ready}");
    assert!(calls.lock().expect("submissions").is_empty());
}

#[test]
fn focus_first_required_argument_and_cancel_before_submission() {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("optional", false), ("name", true)])],
        submissions: submissions.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('o'), &load);
    press(&mut browser, Enter, &load);
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("Enter --name (system.root.name on .)")
    );
    press(&mut browser, Char('r'), &load);
    press(&mut browser, Tab, &load);
    press(&mut browser, Char('x'), &load);
    press(&mut browser, Esc, &load);
    assert!(submissions.lock().expect("submissions").is_empty());
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!("open file")
    };
    assert!(page.create.is_none());
    assert_eq!(page.tree.selected, 0);
}

#[test]
fn cancel_a_queued_submission_before_the_service_can_take_it() -> io::Result<()> {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let fixture = Arc::new(Mutex::new(Fixture {
        types: vec![],
        submissions: submissions.clone(),
    }));
    let busy = fixture.lock().expect("service lock");
    let mut pending = Pending::start(
        fixture.clone(),
        "notes.md".into(),
        "notes.md".into(),
        structure::content_hash(b"before"),
        Operation::Create {
            command: None,
            request: create_request("rust.fn"),
            digest: "candidate".into(),
        },
    )?;
    assert!(pending.cancel());
    drop(busy);
    assert!(pending.join().is_err());
    assert!(submissions.lock().expect("submissions").is_empty());
    Ok(())
}

#[test]
fn refreshing_a_draft_keeps_its_original_revision() {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("name", true)])],
        submissions: submissions.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('o'), &load);
    press(&mut browser, Char('q'), &load);
    let reload = |_: &str| Ok(document(Some("other")));
    browser.refresh(files(None), &reload);
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!("open file")
    };
    let draft = page.create.as_ref().expect("draft survives refresh");
    assert_eq!(draft.revision, "fixture:rust:before");
    assert_ne!(draft.revision, page.document.action_revision);
    press(&mut browser, Esc, &reload);
    assert!(submissions.lock().expect("submissions").is_empty());
}

#[test]
fn unsupported_creation_returns_queued_quit_to_the_outline() {
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: Vec::new(),
        submissions: Default::default(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    for key in [Char('o'), Char('q')] {
        browser.key(key, 12, false, &load);
    }
    let keys = browser.finish_action(&load);
    assert_eq!(keys, [KeyEvent::from(Char('q'))]);
    assert!(browser.handle_key(
        keys[0],
        &render::Paging::default(),
        &load,
        |_, _, _| unreachable!()
    ));
}

#[test]
fn typing_before_discovery_returns_enters_the_inline_field() {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    let service = Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("name", true)])],
        submissions: submissions.clone(),
    }));
    browser.actions = Some(service.clone());
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    let busy = service.lock().expect("lock service");
    for key in [Char('o'), Char('q'), Enter] {
        browser.key(key, 12, false, &load);
    }
    drop(busy);
    browser.finish_action(&load);
    browser.finish_action(&load);
    assert!(submissions.lock().expect("submissions").is_empty());
    press(&mut browser, Char('y'), &load);
    assert_eq!(
        submissions.lock().expect("submissions").as_slice(),
        &[vec![String::from("q")]]
    );
}

#[test]
fn type_and_partial_previews_replay_buffered_fields_but_require_fresh_confirmation() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![
            signature("rust.field", &[("name", true), ("declared-type", true)]),
            signature("rust.fn", &[("name", true)]),
        ],
        submissions: calls.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('o'), &load);
    for key in [Enter, Char('x'), Enter, Char('T'), Enter, Char('y')] {
        browser.key(key, 12, false, &load);
    }
    for _ in 0..3 {
        browser.finish_action(&load);
    }
    assert!(
        snapshot(&browser, 100, 24)
            .0
            .join("\n")
            .contains("Apply reviewed edit?")
    );
    assert!(calls.lock().expect("submissions").is_empty());
    press(&mut browser, Char('y'), &load);
    assert_eq!(calls.lock().expect("submissions")[0], ["x", "T"]);
}

#[test]
fn correcting_a_format_input_preserves_multiline_text_and_explicit_stored_bindings() {
    let mut offer = signature("rust.union", &[("name", true), ("note", true)]);
    offer.properties[1].owner = "first-field".into();
    offer.properties[1].declaration = "demo.note".into();
    let note = offer.properties[1].clone();
    let mut draft = Draft::new(
        "types.rs".into(),
        "rev".into(),
        vec![offer],
        &TagDefinitions::default(),
    );
    let mut first = create_request("rust.union");
    first.scope = Some("source".into());
    first.initialization = vec![
        PropertyBinding {
            owner: ".".into(),
            declaration: "system.root.name".into(),
            value: "U".into(),
        },
        PropertyBinding {
            owner: ".".into(),
            declaration: "review.priority".into(),
            value: "5".into(),
        },
    ];
    draft.receive(
        first,
        ActionPreview::Outstanding {
            scope: "source".into(),
            properties: vec![note],
        },
        &TagDefinitions::default(),
    );
    draft.key(Char('a').into());
    draft.key(KeyEvent::new(Enter, KeyModifiers::ALT));
    draft.key(Char('b').into());
    draft.correct_fields(&TagDefinitions::default());
    let Some(Operation::Preview(unchanged, _)) = draft.key(Enter.into()) else {
        unreachable!()
    };
    assert_eq!(unchanged.scope.as_deref(), Some("source"));
    assert_eq!(unchanged.initialization[2].value, "a\nb");
    assert_eq!(unchanged.initialization[2].owner, "first-field");
    let guides = render::Guides::new(std::iter::once(false), 2);
    let lines = draft.lines(&guides, 80, &Default::default());
    assert_eq!(lines.len(), 4);
    assert!(lines[0].to_string().starts_with("└─"));
    assert!(lines[1].to_string().starts_with("  ├─⚬ "));
    assert!(lines[2].to_string().starts_with("  └─⚬ "));
    draft.key(Char('V').into());
    for width in [5, 80] {
        let lines = draft.lines(&guides, width, &Default::default());
        let spans = &lines[1].spans;
        let caret = spans
            .iter()
            .position(|span| span.style.add_modifier.contains(Modifier::REVERSED))
            .expect("caret");
        assert!(
            spans[..caret].iter().map(Span::width).sum::<usize>() < width,
            "{lines:?}"
        );
    }
    let Some(Operation::Preview(changed, _)) = draft.key(Enter.into()) else {
        unreachable!()
    };
    assert_eq!(changed.scope.as_deref(), Some("source"));
    assert_eq!(changed.initialization.len(), 3);
    assert_eq!(changed.initialization[0].declaration, "review.priority");
    assert_eq!(changed.initialization[0].value, "5");
    assert_eq!(changed.initialization[1].value, "V");
    assert_eq!(changed.initialization[2].value, "a\nb");
    draft.receive(
        unchanged,
        ActionPreview::Complete {
            notes: vec!["store review.priority = 5 on \"types.rs#U\"".into()],
            moves: Vec::new(),
            replacements: Vec::new(),
            node_path: "types.rs#U".into(),
            digest: "candidate".into(),
        },
        &TagDefinitions::default(),
    );
    let mut browser = Browser::new(files(None));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    let Some(Screen::Outline(page)) = browser.opened.as_mut().map(|file| &mut file.screen) else {
        unreachable!()
    };
    page.create = Some(Box::new(draft));
    for key in "ljjjjl".chars() {
        press(&mut browser, Char(key), &load);
    }
    let rows = snapshot(&browser, 110, 30).0.join("\n");
    assert!(
        rows.contains("store review.priority = 5 on \"types.rs#U\""),
        "{rows}"
    );
    assert!(rows.contains("⚬ system.root.name: \"U\""), "{rows}");
    assert!(
        rows.contains("⚬ first-field / demo.note (2 lines)"),
        "{rows}"
    );
    for key in "jjjv".chars() {
        press(&mut browser, Char(key), &load);
    }
    assert_eq!(browser.text_viewer.as_ref().expect("note").text, "a\nb");
}

#[test]
fn creation_help_pages_through_the_active_fields_description_and_constraint() {
    let mut offer = signature("rust.fn", &[("name", true), ("note", true)]);
    offer.properties[0].description = Some(
        "First paragraph.\n\nRead the entire explanation before choosing the function name.".into(),
    );
    offer.properties[0].allowed_values = Some(vec![
        FieldValue::Text("alpha".into()),
        FieldValue::Text("beta".into()),
    ]);
    offer.properties[0].constraint =
        Some("The name must also satisfy the format constraint. END".into());
    offer.properties[1].description = Some("Second field.".into());
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![offer],
        submissions: Default::default(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('o'), &load);
    let first = snapshot(&browser, 26, 12);
    assert!(first.0.join("\n").contains("PgUp/PgDn help") && first.1.more);
    let mut pages = Vec::new();
    let mut page = first.1;
    while page.more {
        assert!(browser.create_key(KeyCode::PageDown.into(), &page));
        let (screen, next) = snapshot(&browser, 26, 12);
        assert!(next.first_row > page.first_row);
        pages.extend(
            screen[screen.len() - next.page_height..]
                .iter()
                .map(|line| line.trim().to_owned()),
        );
        page = next;
    }
    let text = pages.join(" ");
    assert!(
        text.contains("entire explanation") && text.contains("alpha, beta") && text.contains("END"),
        "{text}"
    );
    press(&mut browser, Down, &load);
    assert!(snapshot(&browser, 26, 12).0.join("\n").contains("END"));
    assert!(browser.create_key(KeyCode::PageUp.into(), &page));
    assert!(snapshot(&browser, 26, 12).1.first_row < page.first_row);
    press(&mut browser, Tab, &load);
    let (screen, second) = snapshot(&browser, 64, 18);
    assert!(screen.join("\n").contains("Second field."));
    assert_eq!(second.first_row, Some(0));
    press(&mut browser, KeyCode::BackTab, &load);
    let (screen, reset) = snapshot(&browser, 26, 12);
    assert!(screen.join("\n").contains("PgUp/PgDn help"));
    assert_eq!(reset.first_row, Some(0));
    assert!(screen.join("\n").contains("name: beta"));
}

#[test]
fn rejected_name_wraps_in_the_bottom_bar_and_keeps_source_visible() {
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("name", true)])],
        submissions: Default::default(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('o'), &load);
    for c in "duplicate_with_a_name_far_wider_than_the_terminal".chars() {
        press(&mut browser, Char(c), &load);
    }
    press(&mut browser, Enter, &load);
    let lines = snapshot(&browser, 24, 16).0;
    assert!(lines.iter().any(|row| row.contains("name already exists")));
    assert!(
        lines
            .last()
            .expect("message bar")
            .contains("implementation")
    );
    assert!(lines.iter().any(|row| row.contains("before")));
    let (short, first) = snapshot(&browser, 24, 5);
    assert!(
        short
            .last()
            .expect("message bar")
            .contains("name already exists")
    );
    assert!(first.more);
    browser.key(KeyCode::PageDown, first.page_height, first.more, &load);
    let (next, last) = snapshot(&browser, 24, 5);
    assert!(next.last().expect("message bar").contains("implementation"));
    assert!(!last.more);
    press(&mut browser, Char('z'), &load);
    assert_eq!(snapshot(&browser, 24, 16).0.last().expect("idle bar"), "");
    press(&mut browser, Esc, &load);
    press(&mut browser, Char('m'), &load);
    press(&mut browser, Char('o'), &load);
    press(&mut browser, Enter, &load);
    let minimized = snapshot(&browser, 36, 12).0;
    assert!(
        minimized
            .iter()
            .any(|row| row.contains("Source (minimized)"))
    );
    assert!(minimized.last().expect("message bar").contains("name"));
}

#[test]
fn committed_child_refresh_can_be_retried_after_reopen_and_watcher_updates() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("name", true)])],
        submissions: calls.clone(),
    })));
    let load = |_: &str| {
        let refreshed = calls.lock().expect("submissions").len() == 3;
        Ok(document(refreshed.then_some("fn retry")))
    };
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('o'), &load);
    for c in "retry".chars() {
        press(&mut browser, Char(c), &load);
    }
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('y'), &load);
    let feedback = snapshot(&browser, 40, 20).0.join("\n");
    assert!(feedback.contains("Child created. Press o"));
    assert!(feedback.contains("initial refresh failed"));

    type_line(&mut browser, ":>create", &load);
    press(&mut browser, Enter, &load);
    assert!(
        browser
            .closed_draft_message
            .as_deref()
            .is_some_and(|s| s.contains("unavailable"))
    );
    press(&mut browser, Esc, &load);
    browser.refresh(files(Some("watcher error")), &load);
    press(&mut browser, Esc, &load);
    assert_eq!(browser.focus, crate::Focus::Explorer);
    press(&mut browser, Char('o'), &load);
    assert_eq!(calls.lock().expect("submissions").len(), 1);
    press(&mut browser, Enter, &load);
    assert!(matches!(browser.screen(), Some(Screen::Unavailable { .. })));
    browser.key(Char('o'), 12, false, &load);
    browser.key(Char('o'), 12, false, &load);
    browser.key(KeyCode::BackTab, 12, false, &load);
    browser.finish_action(&load);
    assert_eq!(browser.focus, crate::Focus::Explorer);
    press(&mut browser, KeyCode::BackTab, &load);
    assert!(
        snapshot(&browser, 40, 20)
            .0
            .join("\n")
            .contains("refresh is busy")
    );
    browser.refresh(files(None), &load);
    press(&mut browser, Char('>'), &load);
    browser.wait_for_menu();
    assert!(browser.command_menu.is_none());
    assert_eq!(calls.lock().expect("submissions").len(), 2);
    press(&mut browser, Char('o'), &load);
    assert!(browser.refresh_failures.is_empty());
    assert_eq!(
        calls.lock().expect("submissions").as_slice(),
        &[
            vec!["retry".to_owned()],
            vec!["refresh".to_owned()],
            vec!["refresh".to_owned()]
        ]
    );
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!("open file")
    };
    assert_eq!(
        page.document.outline.nodes[page.tree.selected].path,
        "notes.md#fn retry"
    );
}

#[test]
fn picker_rechecks_only_the_chosen_child_type_before_opening_the_draft() {
    let load = |_: &str| Ok(document(None));
    for revoked in [false, true] {
        let mut browser = Browser::new(files(None));
        let host = Arc::new(Mutex::new(Fixture {
            types: vec![
                signature("rust.fn", &[("old-name", true)]),
                signature("rust.mod", &[]),
            ],
            submissions: Arc::default(),
        }));
        browser.actions = Some(host.clone());
        browser.enter(&load);
        browser.key(Char('A'), 8, false, &load);
        let deadline = Instant::now() + Duration::from_secs(4);
        while !snapshot(&browser, 90, 22)
            .0
            .join("\n")
            .contains("@create-node")
        {
            browser.poll_dialog(&load);
            assert!(Instant::now() < deadline, "picker did not load");
            std::thread::yield_now();
        }
        let mut fresh = vec![signature("rust.mod", &[])];
        if !revoked {
            fresh.push(signature("rust.fn", &[("new-name", true)]));
        }
        host.lock().expect("source actions").types = fresh;
        browser.refresh(files(None), &load);
        for key in [Char('l'), Down, Enter] {
            browser.key(key, 8, false, &load);
        }
        assert!(browser.dialog.is_none());
        browser.key(Char('q'), 8, false, &load);
        assert!(browser.finish_action(&load).is_empty());
        let Some(Screen::Outline(page)) = browser.screen() else {
            unreachable!()
        };
        if revoked {
            assert!(page.create.is_none());
            assert!(
                browser
                    .closed_draft_message
                    .as_deref()
                    .is_some_and(|m| m.contains("rust.fn is no longer available"))
            );
        } else {
            let draft = page.create.as_ref().expect("chosen child draft");
            assert_eq!(draft.types, [signature("rust.fn", &[("new-name", true)])]);
        }
    }
}

#[test]
fn creating_a_required_boolean_uses_the_selected_option_in_preview() {
    let mut offer = signature("markdown.item", &[("checked", true)]);
    offer.properties[0].value_type = ValueType::Boolean;
    let properties = offer.properties.clone();
    let mut draft = Draft::new(
        "notes.md".into(),
        "rev".into(),
        vec![offer],
        &TagDefinitions::default(),
    );
    draft.receive(
        create_request("markdown.item"),
        ActionPreview::Outstanding {
            scope: "scope".into(),
            properties,
        },
        &TagDefinitions::default(),
    );
    assert_eq!(
        draft.value_choices().expect("Boolean dropdown").selected(),
        Some(0)
    );
    draft.key(KeyEvent::new(Char('j'), KeyModifiers::CONTROL));
    assert_eq!(
        draft.value_choices().expect("Boolean dropdown").selected(),
        Some(1)
    );
    let Some(Operation::Preview(request, _)) = draft.key(Enter.into()) else {
        unreachable!()
    };
    assert_eq!(request.initialization[0].value, "true");
}

#[test]
fn repeated_shortcuts_move_the_same_expanded_subtree_and_stop_at_the_boundary() {
    let calls = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: Vec::new(),
        submissions: calls.clone(),
    })));
    let load = |_: &str| {
        let calls = calls.lock().expect("moves");
        let position = calls.last().map_or("notes.md#item.1", |call| &call[2]);
        let node = |i, kind: &str| ScannedNode {
            kind: kind.into(),
            label: kind.into(),
            declared_name: false,
            label_ranges: vec![],
            range: i..i + 1,
            children: vec![],
        };
        let siblings: Vec<_> = (0..3)
            .map(|i| {
                let mut item = node(i, "item");
                let mut child = node(i, "child");
                if format!("notes.md#item.{}", i + 1) == position {
                    child.children.push(node(i, "grandchild"));
                }
                item.children.push(child);
                item
            })
            .collect();
        Ok(scanned_document(
            "markdown",
            "notes.md",
            "abc".into(),
            &siblings,
        ))
    };
    browser.enter(&load);
    browser.key(Down, 12, false, &load);
    browser.key(Char('l'), 12, false, &load);
    browser.key(Down, 12, false, &load);
    browser.key(Char('l'), 12, false, &load);
    browser.key(Char('k'), 12, false, &load);
    let assert_expanded = |browser: &Browser, expected: &str| {
        let Some(Screen::Outline(page)) = browser.screen() else {
            unreachable!()
        };
        let nodes = &page.document.outline.nodes;
        assert_eq!(nodes[page.tree.selected].path, expected);
        let nested = page
            .tree
            .visible()
            .map(|index| &nodes[index].path)
            .filter(|path| path.contains('/'))
            .collect::<Vec<_>>();
        assert_eq!(
            nested.len(),
            2,
            "nested rows should only be visible under the moved subtree: {nested:?}"
        );
        assert!(
            nested
                .iter()
                .all(|path| path.starts_with(&format!("{expected}/")))
        );
    };
    assert_expanded(&browser, "notes.md#item.1");
    let down = KeyEvent::new(Char('j'), KeyModifiers::ALT);
    let up = KeyEvent::new(Char('k'), KeyModifiers::ALT);
    let key = |browser: &mut Browser, key| {
        browser.handle_key(
            key,
            &render::Paging::default(),
            &load,
            |_, _, _| unreachable!(),
        );
        assert!(browser.dialog.is_none());
    };
    key(&mut browser, up);
    assert!(browser.pending_action.is_none());
    key(&mut browser, down);
    key(&mut browser, down);
    let queued = browser.finish_action(&load);
    assert_eq!(queued, [down]);
    assert_expanded(&browser, "notes.md#item.2");
    key(&mut browser, queued[0]);
    browser.finish_action(&load);
    assert_expanded(&browser, "notes.md#item.3");
    key(&mut browser, down);
    assert!(browser.pending_action.is_none());
    key(&mut browser, up);
    browser.finish_action(&load);
    let calls = calls.lock().expect("moves");
    assert_eq!(calls[0], ["notes.md#item.1", "after", "notes.md#item.2"]);
    assert_eq!(calls[1], ["notes.md#item.2", "after", "notes.md#item.3"]);
    assert_eq!(calls[2], ["notes.md#item.3", "before", "notes.md#item.2"]);
    assert_expanded(&browser, "notes.md#item.2");
}

#[test]
fn rejected_move_replays_input_only_for_the_same_selected_revision() {
    let up = KeyEvent::new(Char('k'), KeyModifiers::ALT);
    let load = |_: &str| Ok(document(Some("selected")));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: Vec::new(),
        submissions: Arc::default(),
    })));
    for (selected, revision, replay) in [
        ("notes.md#selected", "fixture:rust:after", true),
        ("notes.md#removed", "fixture:rust:after", false),
        ("notes.md#selected", "earlier", false),
    ] {
        browser.enter(&load);
        browser.key(Down, 1, false, &load);
        browser.start_move(
            selected.into(),
            revision.into(),
            SiblingPlacement {
                direction: MoveDirection::After,
                sibling: "notes.md#protected".into(),
            },
        );
        assert!(browser.create_key(up, &render::Paging::default()));
        let queued = browser.finish_action(&load);
        assert_eq!(queued, if replay { vec![up] } else { Vec::new() });
        assert_eq!(
            browser.closed_draft_message.as_deref(),
            Some("unavailable sibling placement")
        );
    }
}

#[test]
fn explorer_pages_through_sync_failure_and_diagnostics_with_unbound_retry_keys() {
    let load = |_: &str| Ok(document(None));
    let mut listing = files(None);
    listing.messages.push("project warning".into());
    listing.update_notice = Some("update notice".into());
    let mut browser = Browser::new(listing);
    browser.enter(&load);
    browser.refresh_failures.insert(
        "notes.md".into(),
        RefreshFailure {
            open: None,
            verb: ActionVerb::MoveNode,
            scroll: 0,
            node_path: "notes.md#selected".into(),
            error: "refresh failed".into(),
        },
    );
    let prefs = crate::BrowserPreferences::from_yaml(
        "schema: 1\nbrowser: {keymap: {outline: {move_sibling_down: []}}}",
    )
    .expect("preferences");
    browser.keymap = crate::Keymap::new(&prefs).expect("keymap");
    assert!(
        snapshot(&browser, 100, 8)
            .0
            .join("\n")
            .contains("Press Alt+k")
    );
    let prefs = crate::BrowserPreferences::from_yaml(
        "schema: 1\nbrowser: {keymap: {outline: {move_sibling_down: [], move_sibling_up: [], create_child: []}}}"
    ).expect("preferences");
    browser.keymap = crate::Keymap::new(&prefs).expect("keymap");
    browser.set_focus(crate::Focus::Explorer);
    let (screen, paging) = snapshot(&browser, 100, 6);
    assert!(screen.join("\n").contains("Run ardent sync"));
    assert!(screen.join("\n").contains("refresh failed"));
    assert!(paging.more);
    browser.key(KeyCode::PageDown, paging.page_height, paging.more, &load);
    let (screen, paging) = snapshot(&browser, 100, 6);
    assert!(screen.join("\n").contains("project warning"));
    assert!(screen.join("\n").contains("update notice"));
    assert!(!paging.more);
}
