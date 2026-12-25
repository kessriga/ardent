use std::cell::RefCell;
use std::io;
use std::sync::mpsc;

use ardent_core::config::PropertyEditor;
use crossterm::event::KeyCode::{self, Char, Down, Enter, Esc};

use super::Draft;
use crate::Browser;
use crate::render::Paging;
use crate::tests::{editing_document, files};

fn draft(value: &str) -> Draft {
    let document = editing_document(value).expect("editing fixture");
    Draft::new(
        document.edits.values().next().expect("writable row"),
        PropertyEditor::Vim,
        None,
    )
}

fn keys(draft: &mut Draft, commands: &str) {
    for command in commands.chars() {
        draft.edit(Char(command));
    }
}

#[test]
fn unset_allows_required_properties_and_checks_source_removal() -> io::Result<()> {
    use super::{ArgumentEditor, EditKind, Page};
    use ardent_core::config::Config;
    let mut doc = editing_document("true")?;
    doc.tag_definitions = Config::from_yaml(
        "schema: 1
tag-definitions:
  review:
    properties:
      active: {type: boolean, default: true}
      priority: {type: integer, required: true}
      labels: 'list<string>'
",
    )
    .map_err(io::Error::other)?
    .tag_definitions;
    let mut target = doc.edits[&(1, 2)].clone();
    target.kind = EditKind::Source {
        revision: "v1".into(),
        editor: ArgumentEditor::SingleLine,
    };
    target.row_name = "review.active".into();
    doc.edits.insert((1, 2), target.clone());
    doc.declarations.insert((1, 2), target.row_name.clone());
    let mut page = Page::new(doc)?;
    let clear = |page: &Page| page.unset_target(&target, PropertyEditor::Vim);
    assert!(clear(&page)?.is_none());
    page.document
        .source_unsets
        .insert((1, target.row_name.clone()));
    let (draft, operation) = clear(&page)?.expect("native removal");
    assert_eq!(operation.kind.unset_declaration(), Some("review.active"));
    assert!(draft.text.is_empty());
    for (name, available) in [("priority", true), ("labels", true), ("active", true)] {
        target.field = format!("review.{name}");
        target.kind = EditKind::TagField {
            owner: "review".into(),
            declaration: page
                .document
                .definition(&target.field)
                .and_then(|d| d.kind())
                .expect("declared property"),
            local: None,
        };
        let result = page.unset_target(&target, PropertyEditor::Vim)?;
        assert_eq!(result.is_some(), available);
        if let Some((draft, operation)) = result {
            assert!(draft.text.is_empty());
            assert_eq!(
                operation.kind.unset_declaration(),
                Some(target.field.as_str())
            );
        }
    }
    Ok(())
}

#[test]
fn picker_footer_follows_the_preview() {
    use super::PickerPreview;

    let mut draft = draft("12");
    draft.picker = Some(PickerPreview::Editing);
    assert!(draft.edit_status(80).contains("Enter preview"));
    draft.picker = Some(PickerPreview::Pending(None));
    assert!(!draft.edit_status(80).contains("Enter"));
    draft.picker = Some(PickerPreview::Ready {
        digest: "digest".into(),
        review: String::new(),
    });
    assert!(draft.edit_status(80).contains("Enter apply"));
}

#[test]
fn normal_mode_moves_across_an_inline_deadline() {
    let mut d = draft("2028-02-28");
    keys(&mut d, "hllllhr9");
    assert_eq!((d.text.as_str(), d.caret), ("2029-02-28", 3));
    keys(&mut d, "llllllllll");
    assert_eq!(d.caret, 9);
    keys(&mut d, "ihl");
    assert_eq!(d.text, "2029-02-2hl8");
}

#[test]
fn x_deletes_and_r_replaces_one_grapheme_on_the_current_line() {
    let mut d = draft("e\u{301}👩‍💻!\r\nnext");
    keys(&mut d, "x");
    assert_eq!((&d.text[d.caret..], d.caret), ("👩‍💻!\r\nnext", 0));
    keys(&mut d, "rx");
    assert_eq!(
        (&d.text[d.caret..], d.mode_label()),
        ("x!\r\nnext", Some("NORMAL"))
    );
    keys(&mut d, "ew"); // Navigate to the second line.
    assert_eq!(&d.text[d.caret..], "next");
    keys(&mut d, "ex");
    assert_eq!(&d.text[d.caret..], "x");
    keys(&mut d, "xxx");
    assert_eq!((d.text.as_str(), d.caret), ("x!\r\n", 4));
    keys(&mut d, "rx");
    assert_eq!(d.text, "x!\r\n");

    let mut empty_line = draft("a\r\nb");
    keys(&mut empty_line, "xxxrZ");
    assert_eq!((empty_line.text.as_str(), empty_line.caret), ("\r\nb", 0));
}

#[test]
fn escape_cancels_replacement_and_the_next_key_is_a_command() {
    let mut d = draft("12");
    keys(&mut d, "r");
    assert!(!d.discard_on_escape());
    assert_eq!(d.text, "12");
    keys(&mut d, "xrr");
    assert_eq!(d.text, "r");
    assert!(d.discard_on_escape());
}

#[test]
fn insert_positions_and_escape_use_grapheme_boundaries() {
    for (command, expected) in [
        ('i', "  caXt"),
        ('I', "  Xcat"),
        ('a', "  catX"),
        ('A', "  catX"),
    ] {
        let mut d = draft("  cat");
        d.edit(Char('e'));
        keys(&mut d, &format!("{command}X"));
        assert_eq!(d.text, expected);
        assert_eq!(d.mode_label(), Some("INSERT"));
        assert!(!d.discard_on_escape());
        assert!(d.text[d.caret..].starts_with('X'));
        assert_eq!(d.mode_label(), Some("NORMAL"));
    }
    let mut d = draft("");
    assert_eq!(d.mode_label(), Some("INSERT"));
    keys(&mut d, "é");
    assert_eq!(d.text, "é");
    assert!(!d.discard_on_escape());
    assert_eq!(d.caret, 0);
    keys(&mut d, "de");
    assert_eq!((d.text.as_str(), d.caret), ("", 0));
    keys(&mut d, "cb🙂");
    assert_eq!(d.text, "🙂");
}

#[test]
fn words_distinguish_punctuation_and_keep_combining_characters_together() {
    let mut d = draft("e\u{301}_x::β β");
    let positions = [
        ('e', "x::β β"),
        ('w', "::β β"),
        ('e', ":β β"),
        ('w', "β β"),
        ('w', "β"),
        ('b', "β β"),
    ];
    for (key, tail) in positions {
        d.edit(Char(key));
        assert_eq!(&d.text[d.caret..], tail);
    }
    keys(&mut d, "db");
    assert_eq!(d.text, "e\u{301}_xβ β");
    keys(&mut d, "cbZ");
    assert_eq!(d.text, "Zβ β");
}

#[test]
fn operators_delete_different_ranges_and_an_unfinished_operator_can_be_canceled() {
    for (commands, text, mode) in [
        ("dw", "bill", "NORMAL"),
        ("cw", " bill", "INSERT"),
        ("de", " bill", "NORMAL"),
        ("ce", " bill", "INSERT"),
        ("ecw", "pa bill", "INSERT"),
        ("wdb", "bill", "NORMAL"),
        ("wcb", "bill", "INSERT"),
    ] {
        let mut d = draft("pay bill");
        keys(&mut d, commands);
        assert_eq!(
            (d.text.as_str(), d.mode_label()),
            (text, Some(mode)),
            "{commands}"
        );
    }
    let mut d = draft("pay bill");
    keys(&mut d, "d");
    assert!(!d.discard_on_escape());
    keys(&mut d, "w");
    assert_eq!((&d.text[d.caret..], d.text.as_str()), ("bill", "pay bill"));
    assert!(d.discard_on_escape());
}

#[test]
fn both_presets_share_row_selection_validation_save_and_cancel() {
    for preset in [PropertyEditor::Standard, PropertyEditor::Vim] {
        let stored = RefCell::new("old".to_owned());
        let load = |_: &str| editing_document(&stored.borrow());
        let mut browser = Browser::new(files(None));
        browser.property_editor = preset;
        let press = |browser: &mut Browser, key: KeyCode| {
            assert!(!browser.handle_key(
                key.into(),
                &Paging::default(),
                &load,
                |target, value, _| {
                    assert_eq!(target.field, "deadline");
                    let (send, receive) = mpsc::channel();
                    let result = if value.ends_with('!') {
                        value.clone_into(&mut stored.borrow_mut());
                        Ok(())
                    } else {
                        Err(io::Error::other("missing marker").into())
                    };
                    send.send(result.map(|()| None)).expect("live receiver");
                    Ok(receive)
                }
            ));
            browser.poll_save(&load);
        };
        press(&mut browser, Enter);
        press(&mut browser, Down);
        press(&mut browser, KeyCode::Tab);
        press(&mut browser, Char('e'));
        assert!(!browser.typing(), "first row is read-only");
        press(&mut browser, Char('j'));
        press(&mut browser, Char('e'));
        if preset == PropertyEditor::Vim {
            press(&mut browser, Char('A'));
        }
        press(&mut browser, Char('q'));
        press(&mut browser, Enter);
        let cursor = browser.property_cursor().expect("still editing");
        assert_eq!(cursor.error.as_deref(), Some("missing marker"));
        assert_eq!(cursor.draft.as_ref().map(|d| d.text.as_str()), Some("oldq"));
        press(&mut browser, Char('!'));
        if preset == PropertyEditor::Vim {
            press(&mut browser, Esc);
            assert!(browser.typing());
        }
        press(&mut browser, Enter);
        assert_eq!(stored.borrow().as_str(), "oldq!");
        assert_eq!(browser.property_cursor().map(|c| c.row), Some(1));
        press(&mut browser, Char('e'));
        if preset == PropertyEditor::Vim {
            press(&mut browser, Char('I'));
        }
        press(&mut browser, Char('x'));
        press(&mut browser, Esc);
        if preset == PropertyEditor::Vim {
            press(&mut browser, Esc);
        }
        assert!(!browser.typing());
        assert_eq!(stored.borrow().as_str(), "oldq!");
    }
}

#[test]
fn vim_append_accepts_digits_immediately_and_escapes_to_normal() {
    use ardent_core::properties::EditKind;
    use ardent_core::tags::{PropertyDefinition, ValueType};
    use ardent_core::view::FieldValue;

    let load = |_: &str| {
        let mut doc = editing_document("[5]")?;
        doc.declarations.insert((1, 2), "demo.numbers".into());
        doc.property_definitions.insert(
            "demo.numbers".into(),
            PropertyDefinition::new("List<Integer>", true),
        );
        let target = doc.edits.get_mut(&(1, 2)).expect("fixture edit");
        target.field = "demo.numbers".into();
        target.kind = EditKind::Tag {
            declaration: ValueType::IntegerList,
            original: FieldValue::Values(vec![FieldValue::Integer(5)]),
        };
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.property_editor = PropertyEditor::Vim;
    browser.enter(&load);
    let press = |browser: &mut Browser, key: KeyCode| {
        browser.handle_key(key.into(), &Paging::default(), &load, |_, _, _| {
            Err(io::Error::other("unexpected save"))
        });
    };
    for key in [
        Down,
        KeyCode::Tab,
        Char('j'),
        Char('a'),
        Char('4'),
        Char('2'),
        Esc,
        Char('d'),
        Esc,
    ] {
        press(&mut browser, key);
    }
    let item = browser
        .property_cursor()
        .and_then(|cursor| cursor.draft.as_ref())
        .expect("item draft");
    assert_eq!(item.mode_label(), Some("NORMAL"));
    assert_eq!(item.text, "42");
    press(&mut browser, Esc);
    assert!(browser.property_cursor().expect("cursor").draft.is_none());
}

#[test]
fn explicit_property_options_limit_the_inline_editor_and_an_empty_list_stays_empty() {
    use ardent_core::tags::PropertyDefinition;
    use ardent_core::view::FieldValue;

    for (values, required, offered) in [
        (vec!["later", "soon"], false, vec!["later", "soon"]),
        (vec!["", "soon"], false, vec!["", "soon"]),
        (vec!["", "later", "soon"], true, vec!["", "later", "soon"]),
        (vec![""], true, vec![""]),
        (vec![], false, vec![]),
    ] {
        let load = |_: &str| {
            let mut doc = editing_document("soon")?;
            doc.declarations.insert((1, 2), "demo.deadline".into());
            let mut def = PropertyDefinition::new("String", true);
            def.required = required;
            def.choices.resolve(
                values
                    .iter()
                    .map(|value| FieldValue::Text((*value).into()))
                    .collect(),
            );
            doc.property_definitions.insert("demo.deadline".into(), def);
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        let saved = RefCell::new(Vec::new());
        let press = |b: &mut Browser, key: KeyCode| {
            b.handle_key(key.into(), &Paging::default(), &load, |target, text, _| {
                assert_eq!(target.original, "soon");
                saved.borrow_mut().push(text.to_owned());
                let (tx, rx) = mpsc::channel();
                tx.send(Ok(None)).expect("send result");
                Ok(rx)
            });
        };
        browser.enter(&load);
        for key in [Down, KeyCode::Tab, Char('j'), Char('e')] {
            press(&mut browser, key);
        }
        let choices = browser
            .property_cursor()
            .expect("cursor")
            .draft
            .as_ref()
            .expect("draft")
            .value_choices()
            .expect("dropdown");
        assert_eq!(choices.values(), offered);
        assert_eq!(
            choices.selected(),
            Some(offered.iter().position(|v| *v == "soon").unwrap_or(0))
        );
        for key in [KeyCode::Home, Char('z'), Esc, Char('e')] {
            press(&mut browser, key);
        }
        assert!(saved.borrow().is_empty());
        browser.handle_key(
            crossterm::event::KeyEvent::new(Char('k'), crossterm::event::KeyModifiers::CONTROL),
            &Paging::default(),
            &load,
            |_, _, _| unreachable!("navigation does not submit"),
        );
        press(&mut browser, Enter);
        if offered.is_empty() {
            assert!(browser.typing() && saved.borrow().is_empty());
        } else {
            let previous = offered
                .iter()
                .position(|v| *v == "soon")
                .unwrap_or(0)
                .saturating_sub(1);
            assert_eq!(saved.borrow().as_slice(), [offered[previous]]);
        }
    }
}

#[test]
fn refreshing_choices_preserves_highlight_until_the_permitted_values_change() {
    use ardent_core::tags::PropertyDefinition;
    use ardent_core::view::FieldValue;

    let allowed = RefCell::new(vec![
        FieldValue::Text("soon".into()),
        FieldValue::Text("later".into()),
    ]);
    let load = |_: &str| {
        let mut doc = editing_document("soon")?;
        let key = "demo.deadline";
        doc.declarations.insert((1, 2), key.into());
        let mut definition = PropertyDefinition::new("String", true);
        definition.choices.resolve(allowed.borrow().clone());
        doc.property_definitions.insert(key.into(), definition);
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    for key in [Down, KeyCode::Tab, Char('j'), Char('e'), Down] {
        browser.key(key, 5, false, &load);
    }
    browser.refresh(files(None), &load);
    let cursor = browser.property_cursor().expect("property row");
    assert_eq!(
        cursor
            .draft
            .as_ref()
            .and_then(Draft::value_choices)
            .and_then(|choices| choices.selected()),
        Some(1)
    );
    allowed.borrow_mut().clear();
    browser.refresh(files(None), &load);
    let cursor = browser.property_cursor().expect("property row");
    assert!(cursor.draft.is_none());
    assert!(
        cursor
            .error
            .as_deref()
            .is_some_and(|error| error.contains("Allowed values changed"))
    );
    browser.key(Char('e'), 5, false, &load);
    let choices = browser
        .property_cursor()
        .and_then(|c| c.draft.as_ref())
        .and_then(Draft::value_choices)
        .expect("refreshed picker");
    assert!(choices.values().is_empty());
}

#[test]
fn recovery_files_prevent_resubmission_of_an_uncertain_edit() {
    use ardent_core::layout::RecoveryRequired;

    let load = |_: &str| editing_document("old");
    let mut browser = Browser::new(files(None));
    browser.property_editor = PropertyEditor::Standard;
    for key in [Enter, Down, KeyCode::Tab, Char('j'), Char('e')] {
        browser.key(key, 5, false, &load);
    }
    let attempts = std::cell::Cell::new(0);
    for _ in 0..2 {
        browser.handle_key(Enter.into(), &Paging::default(), &load, |_, _, _| {
            let (send, receive) = mpsc::channel();
            attempts.set(attempts.get() + 1);
            let error = io::Error::other(RecoveryRequired("retained at /recovery".into()));
            send.send(Err(error.into())).expect("live receiver");
            Ok(receive)
        });
        if browser.poll_save(&load) {
            assert!(!browser.typing());
            let frame = crate::render::snapshot(&browser, 90, 20).0.join("\n");
            assert!(frame.contains("/recovery"), "{frame}");
        }
    }
    assert_eq!(attempts.get(), 1);
}

#[test]
fn retry_after_a_committed_source_edit_runs_only_the_failed_step() {
    let directory = ardent_core::layout::PublishedDirectory::capture(std::path::Path::new("."))
        .expect("current directory");
    use ardent_core::properties::{EditKind, SaveError};
    for (outcome, retry, operation) in [
        (
            SaveError::Sync {
                node_path: "notes.md#renamed".into(),
                error: "busy".into(),
            },
            EditKind::RefreshSource,
            "sync",
        ),
        (
            SaveError::Reload {
                node_path: "notes.md#renamed".into(),
                error: "busy".into(),
            },
            EditKind::RefreshSource,
            "reload",
        ),
        (
            SaveError::DirectorySync {
                node_path: Some("notes.md#renamed".into()),
                error: ardent_core::layout::DirectorySync {
                    directory: directory.clone(),
                    source: io::Error::other("busy"),
                },
            },
            EditKind::SyncDirectory(directory),
            "directory sync",
        ),
    ] {
        let outcome = RefCell::new(Some(outcome));
        let load = |_: &str| {
            let mut document = editing_document("old")?;
            for edit in document.edits.values_mut() {
                edit.kind = EditKind::Source {
                    editor: ardent_core::actions::ArgumentEditor::SingleLine,
                    revision: "r1".into(),
                };
            }
            Ok(document)
        };
        let mut browser = Browser::new(files(None));
        browser.property_editor = PropertyEditor::Standard;
        for key in [Enter, Down, KeyCode::Tab, Char('j'), Char('e')] {
            browser.key(key, 5, false, &load);
        }
        let attempts = RefCell::new(Vec::new());
        for key in [Enter, Char('!'), Enter] {
            browser.handle_key(key.into(), &Paging::default(), &load, |target, _, _| {
                let (send, receive) = mpsc::channel();
                let result = if matches!(target.kind, EditKind::Source { .. }) {
                    Err(outcome
                        .borrow_mut()
                        .take()
                        .expect("only submit the edit once"))
                } else {
                    assert_eq!(target.node, "notes.md#renamed");
                    Ok(())
                };
                attempts.borrow_mut().push(target.kind.clone());
                send.send(result.map(|()| None)).expect("live receiver");
                Ok(receive)
            });
            let first = attempts.borrow().len() == 1 && key == Enter;
            if first {
                browser.refresh(files(None), &|_| {
                    Err(io::Error::other("Source changed before sync."))
                });
            }
            browser.poll_save(&load);
            if first {
                let frame = crate::render::snapshot(&browser, 90, 20).0.join("\n");
                assert!(
                    frame.contains(&format!("Press Enter to retry {operation}")),
                    "{frame}"
                );
            }
        }
        assert_eq!(
            *attempts.borrow(),
            [
                EditKind::Source {
                    editor: ardent_core::actions::ArgumentEditor::SingleLine,
                    revision: "r1".into()
                },
                retry
            ]
        );
        assert!(!browser.typing());
    }
}
