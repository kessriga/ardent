use std::io;

use ardent_core::properties::{EditKind, Property};
use crossterm::event::KeyCode::{self, Char, Down, Enter};

use super::*;
use crate::tests::{files, scanned_document};

fn document(_: &str) -> io::Result<Document> {
    let mut doc = scanned_document("sample", "notes.md", String::new(), &[]);
    doc.declarations.insert((0, 0), "root.type".into());
    Arc::make_mut(&mut doc.properties).insert(
        0,
        vec![Property {
            name: "type".into(),
            value: doc.outline.nodes[0].type_tag.clone(),
            inline: false,
        }],
    );
    Ok(doc)
}

fn set_offers(browser: &mut Browser, supported: bool) {
    let page = browser
        .opened
        .as_mut()
        .and_then(|file| match &mut file.screen {
            Screen::Outline(page) => Some(page),
            _ => None,
        })
        .expect("open page");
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
            signature: Signature::default(),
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

#[test]
fn enabled_edits_use_the_selected_grant_and_follow_rediscovery() {
    let mut browser = Browser::new(files(None));
    browser.enter(&document);
    set_offers(&mut browser, true);
    press(&mut browser, &[Char('p'), Down, Char('l'), Down, Char('p')]);
    let screen = crate::render::snapshot(&browser, 90, 24).0.join("\n");
    assert!(
        screen.contains("@set-property properties")
            && screen.contains("arguments: property, value"),
        "{screen}"
    );
    for name in [
        "▸ arguments:",
        "▸ property:",
        "▸ allowed-values:",
        "▸ visibility",
    ] {
        let selected = |browser: &Browser| {
            crate::render::snapshot(browser, 90, 30)
                .0
                .iter()
                .any(|line| line.contains('>') && line.contains(name))
        };
        for _ in 0..16 {
            if selected(&browser) {
                break;
            }
            press(&mut browser, &[Down]);
        }
        assert!(selected(&browser), "expected to select {name}");
        press(&mut browser, &[Char('l')]);
    }
    press(&mut browser, &[Down, Char('e')]);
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
        screen.contains("⁘action.enabled properties") && screen.contains("value-type: Boolean"),
        "{screen}"
    );
}

#[test]
fn a_catalog_action_opens_inside_an_instance_action_with_the_same_label() {
    let mut browser = Browser::new(files(None));
    browser.enter(&document);
    set_offers(&mut browser, true);
    press(
        &mut browser,
        &[Char('p'), Down, Char('l'), Down, Char('p'), Char('t')],
    );
    let screen = |browser: &Browser| crate::render::snapshot(browser, 100, 32).0.join("\n");
    assert!(screen(&browser).contains("#action properties"));
    for _ in 0..16 {
        if screen(&browser).contains("> ▸ actions:") {
            break;
        }
        press(&mut browser, &[Down]);
    }
    press(&mut browser, &[Char('l'), Down]);
    let catalog = screen(&browser);
    assert!(catalog.contains(">   ▸ @set-property"), "{catalog}");
    press(&mut browser, &[Char('p')]);
    assert!(screen(&browser).contains("arguments: property, value"));
    press(&mut browser, &[KeyCode::Esc]);
    assert_eq!(screen(&browser), catalog);
}
