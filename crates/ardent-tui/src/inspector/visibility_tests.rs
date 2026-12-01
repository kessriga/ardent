use std::cell::Cell;
use std::io;
use std::sync::{Arc, mpsc};

use ardent_core::config::Config;
use ardent_core::properties::{EditKind, Property};
use ardent_core::theme::Rgb;
use crossterm::event::KeyCode::{self, Backspace, Char, Down, Enter, Esc, Right};
use crossterm::event::KeyEvent;

use crate::editor::PropertyList;
use crate::render::{Paging, snapshot};
use crate::tests::{editing_document, files};
use crate::{Browser, Document};

fn document(visible: bool) -> io::Result<Document> {
    let mut doc = editing_document("tomorrow")?;
    doc.tag_definitions = Config::from_yaml(&format!(
        "schema: 1\ntag-definitions:\n  review: {{base: [tag], color: '#123456', properties: {{priority: {{type: integer, visible: {visible}}}}}}}"
    )).map_err(io::Error::other)?.tag_definitions;
    doc.tags.insert(1, vec![("review".into(), Rgb(1, 2, 3))]);
    let rows = Arc::make_mut(&mut doc.properties)
        .get_mut(&1)
        .expect("properties");
    doc.edits.clear();
    for (i, (name, value, key)) in [
        ("type", "markdown.paragraph", "root.type"),
        ("tags", "#review", "root.tags"),
        ("priority", "7", "review.priority"),
    ]
    .into_iter()
    .enumerate()
    {
        rows[i] = Property {
            name: name.into(),
            value: value.into(),
            inline: visible && i == 2,
        };
        doc.declarations.insert((1, i), key.into());
    }
    Ok(doc)
}

#[test]
fn edit_inline_visibility_through_the_declaration_and_keep_it_open_after_hiding() {
    let visible = Cell::new(true);
    let load = |_: &str| document(visible.get());
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, Char('e'), Char('p'), Down, Down, Char('e')] {
        press(&mut browser, key);
    }
    assert!(browser.typing());
    for key in [Backspace, Backspace, Backspace, Backspace, Char('x')] {
        press(&mut browser, key);
    }
    browser.handle_key(
        KeyEvent::from(Enter),
        &Paging::default(),
        &load,
        |target, text, _| {
            assert_eq!(target.kind, EditKind::PropertyVisibility);
            assert_eq!(target.field, "review.priority");
            assert_eq!(target.entry, "tag-definitions");
            assert_eq!(target.original, "true");
            assert_eq!(text, "x");
            Err(io::Error::other("expected a Boolean"))
        },
    );
    let screen = |b: &Browser| snapshot(b, 90, 25).0.join("\n");
    assert!(screen(&browser).contains("expected a Boolean"));
    browser.refresh(files(None), &load);
    assert!(browser.typing());
    press(&mut browser, Esc);
    assert!(!browser.typing());
    assert!(screen(&browser).contains("> ⚬ visible: true"));
    for key in [Char('e'), Backspace, Backspace, Backspace, Backspace] {
        press(&mut browser, key);
    }
    for ch in "false".chars() {
        press(&mut browser, Char(ch));
    }
    browser.handle_key(
        KeyEvent::from(Enter),
        &Paging::default(),
        &load,
        |target, draft, _| {
            assert_eq!(target.field, "review.priority");
            assert_eq!(draft, "false");
            visible.set(false);
            let (sender, pending) = mpsc::channel();
            sender.send(Ok(())).expect("live receiver");
            Ok(pending)
        },
    );
    assert!(browser.poll_save(&load));
    let after = screen(&browser);
    assert!(
        after.contains("review.priority") && after.contains("> ⚬ visible: false"),
        "{after}"
    );
    press(&mut browser, Esc);
    let cursor = browser.property_cursor().expect("property list");
    assert!(cursor.list == PropertyList::Modal);
    assert!(screen(&browser).contains("> ⚬ priority: 7"));
}

fn select(browser: &mut Browser, needle: &str, load: &impl Fn(&str) -> io::Result<Document>) {
    for _ in 0..32 {
        if snapshot(browser, 90, 32)
            .0
            .iter()
            .any(|row| row.contains(needle))
        {
            return;
        }
        browser.key(Down, 5, false, load);
    }
    let text = snapshot(browser, 90, 32).0.join("\n");
    assert!(text.contains(needle), "{needle}\n{text}");
}

#[test]
fn edit_an_unset_member_in_the_tag_catalog_while_builtins_remain_read_only() {
    let load = |_: &str| {
        let mut doc = document(false)?;
        Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("node")
            .pop();
        doc.declarations.remove(&(1, 2));
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key: KeyCode| b.key(key, 5, false, &load);
    for key in [Down, Char('p'), Down, Right, Down, Char('t')] {
        press(&mut browser, key);
    }
    select(&mut browser, "> ▸ properties:", &load);
    press(&mut browser, Right);
    select(&mut browser, ">   ▸ property: review.priority", &load);
    press(&mut browser, Right);
    select(&mut browser, ">     ⚬ visible: false", &load);
    press(&mut browser, Char('e'));
    assert!(browser.typing());
    press(&mut browser, Esc);
    assert!(
        snapshot(&browser, 90, 32)
            .0
            .iter()
            .any(|line| line.contains(">     ⚬ visible: false"))
    );
    press(&mut browser, Char('p'));
    select(&mut browser, "> ⚬ visible: false", &load);
    press(&mut browser, Char('e'));
    assert!(!browser.typing());
}
