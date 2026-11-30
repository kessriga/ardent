//! Display every property of the selected node in its document order.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::Clear;

use super::{Paging, modal_errors, pane, property_line, selected_list};
use crate::Page;
use crate::editor::PropertyCursor;

pub(super) fn draw(frame: &mut Frame<'_>, open: &Page, cursor: &PropertyCursor) -> Paging {
    let screen = frame.area();
    let width = screen.width.saturating_sub(screen.width / 6).min(90);
    let height = screen.height.saturating_sub(screen.height / 4);
    let area = Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, area);
    let body = pane(frame, area, "Properties", true);
    let (list, paging) = modal_errors(frame, body, cursor);
    let node = open.tree.selected;
    let height = usize::from(list.height);
    let start = (cursor.row + 1).saturating_sub(height);
    let rows = open.properties(node);
    if rows.is_empty() {
        frame.render_widget("No properties", list);
    } else {
        let items = rows
            .iter()
            .enumerate()
            .skip(start)
            .take(height)
            .map(|(index, property)| {
                let draft = cursor.draft.as_ref().filter(|_| index == cursor.row);
                let read_only = !open.document.edits.contains_key(&(node, index));
                property_line("", property, read_only, draft, list.width.into())
            });
        selected_list(frame, list, items, cursor.row.saturating_sub(start));
    }
    paging
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io;
    use std::sync::{Arc, mpsc};

    use ardent_core::config::BrowserPreferences;
    use ardent_core::properties::{EditKind, Property};
    use crossterm::event::KeyCode::{BackTab, Char, Down, Enter, Esc, PageDown, Tab, Up};
    use ratatui::{Terminal, backend::TestBackend, style::Modifier};

    use super::*;
    use crate::keymap::Keymap;
    use crate::render::{draw, snapshot};
    use crate::tests::{editing_document, files};
    use crate::{Browser, Focus, Screen};

    #[test]
    fn scrolling_and_closing_the_list_preserve_the_underlying_panes() {
        let load = |_: &str| {
            let mut doc = editing_document("Friday")?;
            let rows = Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("node");
            rows.extend((0..20).map(|n| Property {
                name: format!("extra-{n}"),
                value: "value".into(),
                inline: false,
            }));
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        let key = |browser: &mut Browser, key| browser.key(key, 3, true, &load);
        key(&mut browser, Char('p'));
        key(&mut browser, Char('e'));
        assert!(!browser.typing());
        assert!(
            snapshot(&browser, 60, 14)
                .0
                .join("\n")
                .contains("No properties")
        );
        key(&mut browser, Esc);
        key(&mut browser, Down);
        key(&mut browser, PageDown);
        for inline_open in [false, true] {
            if inline_open {
                key(&mut browser, Tab);
            }
            let before = snapshot(&browser, 60, 14).0;
            key(&mut browser, Char('p'));
            assert!(
                snapshot(&browser, 60, 14)
                    .0
                    .join("\n")
                    .contains("> ⚬ hidden:")
            );
            key(&mut browser, Up);
            key(&mut browser, BackTab);
            assert_eq!(browser.focus, Focus::Outline);
            for _ in 0..25 {
                key(&mut browser, Char('j'));
            }
            for (w, h) in [(60, 14), (28, 7)] {
                assert!(
                    snapshot(&browser, w, h)
                        .0
                        .join("\n")
                        .contains("> ⚬ extra-19: value")
                );
            }
            key(&mut browser, Char('k'));
            key(&mut browser, PageDown);
            assert!(
                snapshot(&browser, 60, 14)
                    .0
                    .join("\n")
                    .contains("> ⚬ extra-18: value")
            );
            key(&mut browser, Esc);
            assert_eq!(snapshot(&browser, 60, 14).0, before);
            assert!(
                matches!(browser.screen(), Some(Screen::Outline(p)) if p.tree.properties_open(1) == inline_open)
            );
        }
    }

    #[test]
    fn hidden_targets_use_their_own_editor_and_return_to_the_modal() -> io::Result<()> {
        let prefs = BrowserPreferences::from_yaml(
            "schema: 1\nbrowser: {keymap: {outline: {show_properties: o}, properties: {next: n, edit: x}}}",
        ).expect("test bindings");
        for kind in [EditKind::Stored, EditKind::String, EditKind::Formula] {
            let value = RefCell::new(String::from("123"));
            let load = |_: &str| {
                let mut doc = editing_document(&value.borrow())?;
                let rows = Arc::make_mut(&mut doc.properties)
                    .get_mut(&1)
                    .expect("node");
                rows[1].name = "deadline".into();
                rows[2].inline = false;
                doc.edits.get_mut(&(1, 2)).expect("writable row").kind = kind;
                Ok(doc)
            };
            let mut browser = Browser::new(files(None));
            browser.keymap = Keymap::new(&prefs).expect("valid bindings");
            browser.enter(&load);
            let key = |browser: &mut Browser, key| browser.key(key, 4, false, &load);
            for code in [Down, Char('o'), Char('n'), Char('x')] {
                key(&mut browser, code);
            }
            assert!(!browser.typing());
            key(&mut browser, Char('n'));
            key(&mut browser, Char('x'));
            assert!(browser.typing());
            let mut terminal = Terminal::new(TestBackend::new(74, 18)).expect("test terminal");
            terminal
                .draw(|frame| {
                    draw(frame, &browser);
                })
                .expect("test frame");
            assert!(
                terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .any(|c| c.modifier.contains(Modifier::REVERSED))
            );
            let screen = snapshot(&browser, 74, 18).0.join("\n");
            assert!(screen.contains("123"));
            assert_eq!(screen.contains("┌─ deadline "), kind == EditKind::Formula);

            key(&mut browser, Char('4'));
            key(&mut browser, Enter);
            assert!(
                snapshot(&browser, 74, 18)
                    .0
                    .join("\n")
                    .contains("no save callback")
            );
            assert!(browser.typing());
            browser.handle_key(
                Enter.into(),
                &Paging::default(),
                &load,
                |target, text, _| {
                    assert_eq!(
                        (target.kind, target.entry.as_str(), target.field.as_str()),
                        (kind, "abc", "deadline")
                    );
                    text.clone_into(&mut value.borrow_mut());
                    let (tx, rx) = mpsc::channel();
                    tx.send(Ok(())).expect("pending save");
                    Ok(rx)
                },
            );
            assert!(browser.poll_save(&load));
            assert!(
                snapshot(&browser, 74, 18)
                    .0
                    .join("\n")
                    .contains("> ⚬ deadline: 1234")
            );
            key(&mut browser, Char('x'));
            key(&mut browser, Char('5'));
            key(&mut browser, Esc);
            assert!(!browser.typing());
            assert_eq!(value.borrow().as_str(), "1234");
            assert_eq!(browser.property_cursor().expect("modal").row, 2);

            key(&mut browser, Char('x'));
            browser.refresh(files(None), &|path| {
                let mut doc = load(path)?;
                doc.edits.clear();
                Ok(doc)
            });
            assert!(!browser.typing());
            assert!(
                snapshot(&browser, 74, 18)
                    .0
                    .join("\n")
                    .contains("selected field is no longer available")
            );
        }
        Ok(())
    }
}
