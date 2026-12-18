use std::io;

use ardent_core::config::Config;
use ardent_core::properties::{EditKind, Property};
use crossterm::event::KeyCode::{self, Char, Enter};

use super::*;
use crate::tests::{files, scanned_document};

fn document(_: &str) -> io::Result<Document> {
    let mut doc = scanned_document("sample", "notes.md", String::new(), &[]);
    doc.declarations.insert((0, 0), "system.root.base".into());
    Arc::make_mut(&mut doc.properties).insert(
        0,
        vec![Property {
            name: "base".into(),
            value: doc.outline.nodes[0].type_tag.clone(),
            inline: false,
        }],
    );
    Ok(doc)
}

fn page_mut(browser: &mut Browser) -> &mut Page {
    browser
        .opened
        .as_mut()
        .and_then(|file| match &mut file.screen {
            Screen::Outline(page) => Some(page),
            _ => None,
        })
        .expect("open page")
}

fn set_offers(browser: &mut Browser, supported: bool) {
    let page = page_mut(browser);
    let node = &page.document.outline.nodes[0];
    page.inspected_actions.entries.insert(
        node.path.clone(),
        vec![InspectorAction {
            rejection: None,
            declaration: None,
            contributors: vec![node.type_tag.clone()],
            key: "set-property sample.fn.visibility".into(),
            node_path: node.path.clone(),
            label: "set-property visibility".into(),
            arguments: Vec::new(),
            enabled: supported,
            supported,
            can_change_enabled: supported,
        }],
    );
    page.restore_instance_action_cursor();
}

fn press(browser: &mut Browser, keys: &[KeyCode]) {
    for &key in keys {
        browser.key(key, 8, false, &document);
    }
}

fn select(browser: &mut Browser, label: &str) {
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!("document open");
    };
    let cursor = browser.property_cursor().expect("property viewer");
    let level = cursor.inspections.last();
    let (folds, root) = level.map_or((&cursor.folds, cursor.row), |i| (&i.folds, i.row));
    let rows = page.fold_rows(cursor.list, level.map(|i| i.source()), folds);
    let current = folds.position(&rows, root);
    let target = rows[current..]
        .iter()
        .find(|row| {
            row.property.name == label
                || (row.property.name.is_empty() && row.property.value == label)
        })
        .expect("inspector row")
        .path
        .clone();
    browser.select_inspector_path(
        &target.iter().map(String::as_str).collect::<Vec<_>>(),
        &document,
    );
}

fn open_instance_action(browser: &mut Browser) {
    press(browser, &[Char('p')]);
    select(browser, "actions");
    press(browser, &[Char('l')]);
    select(browser, "@set-property");
    press(browser, &[Char('p')]);
}

#[test]
fn action_diagnostics_follow_the_selected_node() {
    let mut browser = Browser::new(files(None));
    browser.enter(&|_| crate::tests::editing_document("tomorrow"));
    let page = page_mut(&mut browser);
    let path = page.document.outline.nodes[page.tree.selected].path.clone();
    page.inspected_actions
        .failures
        .insert(path, "discovery failed".into());
    assert!(
        browser
            .messages()
            .any(|message| message == "discovery failed")
    );
    press(&mut browser, &[KeyCode::Down]);
    assert!(
        !browser
            .messages()
            .any(|message| message == "discovery failed")
    );
    press(&mut browser, &[KeyCode::Up]);
    assert!(
        browser
            .messages()
            .any(|message| message == "discovery failed")
    );
}

#[test]
fn refreshed_action_rows_stay_visible_until_the_current_offers_arrive() {
    let mut browser = Browser::new(files(None));
    browser.enter(&document);
    set_offers(&mut browser, true);
    press(&mut browser, &[Char('p')]);
    select(&mut browser, "actions");
    press(&mut browser, &[Char('l')]);
    let screen = |browser: &Browser| crate::render::snapshot(browser, 90, 32).0.join("\n");
    let before = screen(&browser);
    assert!(before.contains("@set-property"));
    for _ in 0..2 {
        browser.refresh(files(None), &document);
        assert_eq!(screen(&browser), before);
        let page = page_mut(&mut browser);
        assert!(!page.action_restriction_ready(&page.document.outline.nodes[0].path));
        assert_eq!(page.next_action_subject(), Some(0));
    }
    let page = page_mut(&mut browser);
    let path = page.document.outline.nodes[0].path.clone();
    page.inspected_actions.entries.insert(path, Vec::new());
    assert!(!screen(&browser).contains("@set-property"));
}

#[test]
fn standalone_inspection_shows_per_node_support_without_project_controls() -> io::Result<()> {
    use ardent_core::actions::PropertyAction;
    use ardent_core::tags::FormatTag;

    let mut doc = document("")?;
    let tag = doc.outline.nodes[0].type_tag.clone();
    doc.tag_definitions.extend_format_metadata(
        [(
            tag.clone(),
            FormatTag {
                set_properties: vec![format!("{tag}.return-type"), format!("{tag}.visibility")],
                ..Default::default()
            },
        )]
        .into(),
    );
    let return_type = format!("{tag}.return-type");
    let mut browser = Browser::new(files(None));
    browser.open_single_document(
        doc,
        Arc::new(move |node, _| {
            Ok(AvailableActions {
                set_property: vec![PropertyAction {
                    node_path: node.into(),
                    property: "return-type".into(),
                    declaration: return_type.clone(),
                    constraint: "Rust type".into(),
                }],
                ..Default::default()
            })
        }),
    )?;
    press(&mut browser, &[Char('p')]);
    browser.poll_instance_actions();
    let worker = browser
        .inspector_worker
        .take()
        .expect("source action lookup");
    assert!(worker.finish(page_mut(&mut browser)));
    let screen = crate::render::snapshot(&browser, 110, 30).0.join("\n");
    assert!(
        screen.contains("@set-property")
            && !screen.contains("@create-node")
            && !screen.contains("@add-property"),
        "{screen}"
    );
    select(&mut browser, "actions");
    press(&mut browser, &[Char('l')]);
    select(&mut browser, "@set-property");
    press(&mut browser, &[Char('p')]);
    for name in ["arguments", "property", "allowed-values"] {
        select(&mut browser, name);
        press(&mut browser, &[Char('l')]);
    }
    for (name, enabled) in [("return-type", true), ("visibility", false)] {
        select(&mut browser, name);
        press(&mut browser, &[Char('l')]);
        select(&mut browser, "enabled");
        let screen = crate::render::snapshot(&browser, 110, 30).0.join("\n");
        assert!(
            screen
                .lines()
                .any(|line| line.contains('>') && line.contains(&format!("enabled: {enabled}"))),
            "{screen}"
        );
        press(&mut browser, &[Char('e')]);
        assert!(!browser.typing());
    }
    Ok(())
}

#[test]
fn a_reused_tag_name_does_not_hide_the_saved_action_override() {
    let mut browser = Browser::new(files(None));
    browser.enter(&document);
    let page = page_mut(&mut browser);
    page.document
        .tag_definitions
        .extend_format_metadata([("demo.rename".into(), Default::default())].into());
    let path = page.document.outline.nodes[0].path.clone();
    let actions = describe_instance(
        &page.document,
        0,
        InspectedActions {
            supported: AvailableActions::default(),
            disabled: [(path.clone(), ["demo.rename".into()].into())].into(),
        },
    );
    page.inspected_actions.entries.insert(path, actions);
    press(&mut browser, &[Char('p')]);
    select(&mut browser, "actions");
    press(&mut browser, &[Char('l')]);
    select(&mut browser, "@demo.rename");
    press(&mut browser, &[Char('p')]);
    select(&mut browser, "enabled");
    press(&mut browser, &[Char('e')]);
    let draft = browser
        .property_cursor()
        .and_then(|c| c.draft.as_ref())
        .expect("override editor");
    assert!(matches!(draft.kind(), EditKind::ActionEnabled { .. }));
    assert_eq!(draft.text, "false");
}

#[test]
fn enabled_edits_use_the_selected_grant_and_follow_rediscovery() {
    let mut browser = Browser::new(files(None));
    browser.enter(&document);
    set_offers(&mut browser, true);
    open_instance_action(&mut browser);
    let screen = crate::render::snapshot(&browser, 90, 30).0.join("\n");
    assert!(
        screen.contains("@set-property properties")
            && screen.contains("arguments: [property, value]"),
        "{screen}"
    );
    for name in ["arguments", "property", "allowed-values", "visibility"] {
        select(&mut browser, name);
        press(&mut browser, &[Char('l')]);
    }
    select(&mut browser, "enabled");
    press(&mut browser, &[Char('e')]);
    let cursor = browser.property_cursor().expect("viewer");
    let draft = cursor.draft.as_ref().expect("enabled editor");
    assert!(matches!(draft.kind(), EditKind::ActionEnabled { .. }));
    assert_eq!(draft.text, "true");
    press(&mut browser, &[KeyCode::Up]);
    assert!(browser.edit_key(Enter, |target, text, _| {
        assert_eq!(target.field, "set-property sample.fn.visibility");
        assert_eq!(target.original, "true");
        assert_eq!(text, "false");
        let (sender, receiver) = std::sync::mpsc::channel();
        sender.send(Ok(None)).expect("return saved override");
        Ok(receiver)
    }));
    assert!(browser.poll_save(&document));
    // Reload has begun, but the nested viewer still shows its last snapshot.
    press(&mut browser, &[Char('e')]);
    assert!(!browser.typing());
    set_offers(&mut browser, false);
    let screen = crate::render::snapshot(&browser, 90, 24).0.join("\n");
    assert!(
        screen
            .lines()
            .any(|line| line.contains('>') && line.contains("⚬ enabled: false")),
        "{screen}"
    );
    press(&mut browser, &[Char('e')]);
    assert!(!browser.typing());
    press(&mut browser, &[Char('p')]);
    let screen = crate::render::snapshot(&browser, 90, 24).0.join("\n");
    assert!(
        screen.contains("⁘system.action.enabled properties") && screen.contains("type: Boolean"),
        "{screen}"
    );
}

#[test]
fn losing_an_action_choice_cancels_its_declaration_draft() {
    let load = |path: &str| {
        let mut doc = document(path)?;
        doc.tag_definitions = Config::from_yaml(
            "schema: 1\ntag-definitions:\n  sample.fn: {color: '#123456', properties: {visibility: string}}",
        )
        .map_err(io::Error::other)?
        .tag_definitions;
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    set_offers(&mut browser, true);
    open_instance_action(&mut browser);
    for name in ["arguments", "property", "allowed-values"] {
        select(&mut browser, name);
        press(&mut browser, &[Char('l')]);
    }
    select(&mut browser, "visibility");
    press(&mut browser, &[Char('p')]);
    select(&mut browser, "description");
    browser.refresh(files(None), &load);
    assert!(browser.edit_key(Char('x'), |_, _, _| unreachable!(
        "cached row submitted an unset"
    )));
    set_offers(&mut browser, true);
    let mut submitted = false;
    browser.edit_key(Char('x'), |_, _, _| {
        submitted = true;
        Err(io::Error::other("unset rejected"))
    });
    assert!(submitted);
    press(&mut browser, &[Char('e'), Char('x')]);
    let cursor = browser.property_cursor().expect("property viewer");
    let draft = cursor.draft.as_ref().expect("declaration editor");
    assert!(matches!(draft.kind(), EditKind::Declaration { .. }));

    browser.refresh(files(None), &load);
    let page = page_mut(&mut browser);
    let node = page.document.outline.nodes[0].path.clone();
    page.inspected_actions.entries.insert(node, Vec::new());
    page.restore_instance_action_cursor();

    let cursor = browser.property_cursor().expect("property viewer");
    assert!(cursor.draft.is_none());
    assert!(cursor.inspections.is_empty());
    assert!(
        cursor
            .error
            .as_deref()
            .is_some_and(|text| text.contains("no longer available"))
    );
}

#[test]
fn a_catalog_action_opens_inside_an_instance_action_with_the_same_label() {
    let mut browser = Browser::new(files(None));
    browser.enter(&document);
    set_offers(&mut browser, true);
    open_instance_action(&mut browser);
    let screen = |browser: &Browser| crate::render::snapshot(browser, 100, 32).0.join("\n");
    let instance = screen(&browser);
    assert!(
        instance.contains("┄ @system.action ┄") && instance.contains("final: false"),
        "{instance}"
    );
    assert!(!instance.contains("┄ #system.tag "), "{instance}");
    browser.select_inspector_path(&["system.tag.final"], &document);
    press(&mut browser, &[KeyCode::Tab]);
    let folded = screen(&browser);
    assert!(
        folded.contains("│> ┄ @system.action... ") && !folded.contains("final: false"),
        "{folded}"
    );
    press(&mut browser, &[KeyCode::BackTab]);
    browser.select_inspector_path(&["system.root.base"], &document);
    press(&mut browser, &[Char('t')]);
    assert!(screen(&browser).contains("@system.action properties"));
    browser.select_inspector_path(&["system.tag.final"], &document);
    press(&mut browser, &[KeyCode::Tab]);
    let prototype = screen(&browser);
    assert!(
        prototype.contains("│> ┄ #system.tag... ") && !prototype.contains("final: true"),
        "{prototype}"
    );
    press(&mut browser, &[KeyCode::Tab]);
    browser.select_inspector_path(&["system.tag.actions"], &document);
    press(&mut browser, &[Char('l')]);
    select(&mut browser, "@set-property");
    let catalog = screen(&browser);
    assert!(catalog.contains("> ├─▸ @set-property"), "{catalog}");
    press(&mut browser, &[Char('p')]);
    assert!(screen(&browser).contains("arguments: [property, value]"));
    press(&mut browser, &[KeyCode::Esc]);
    assert_eq!(screen(&browser), catalog);
}

#[test]
fn preconditions_keep_the_failed_action_visible_and_prevent_toggling() -> io::Result<()> {
    let mut doc = document("")?;
    doc.tag_definitions = Config::from_yaml(
        r#"schema: 1
tag-definitions:
  task.markDone: {base: system.action}
  task: {actions: [[workspace, task.markDone]]}
  recurring:
    preconditions:
      task.markDone: [{name: ready, formula: 'false', message: Wait}]
"#,
    )
    .map_err(io::Error::other)?
    .tag_definitions;
    doc.outline.nodes[0].type_tag = "task".into();
    doc.tags.insert(0, vec!["recurring".into()]);
    let path = doc.outline.nodes[0].path.clone();
    let reason = "#recurring.@task.markDone.ready: Wait";
    let actions = describe_instance(
        &doc,
        0,
        InspectedActions {
            supported: AvailableActions {
                blocked: [(path, [("task.markDone".into(), reason.into())].into())].into(),
                ..Default::default()
            },
            disabled: Default::default(),
        },
    );
    let row = actions
        .iter()
        .find(|row| row.key == "task.markDone")
        .expect("visible grant");
    assert_eq!(row.rejection.as_deref(), Some(reason));
    assert!(!row.enabled && !row.can_change_enabled);
    Ok(())
}
