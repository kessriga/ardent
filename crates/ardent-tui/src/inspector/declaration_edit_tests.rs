use std::cell::Cell;
use std::io;
use std::sync::{Arc, mpsc};

use ardent_core::config::Config;
use ardent_core::layout::{DirectorySync, PublishedDirectory};
use ardent_core::properties::SaveError;
use ardent_core::properties::{DeclarationField, EditKind, EditTarget, Property, PropertyOwner};
use ardent_core::tags::{
    DeclarationValue, DeclaredType, MemberDefinition, ReferenceType, TAG_VIEW, ValueType,
};
use crossterm::event::KeyCode::{self, Backspace, Char, Down, Enter, Esc, Right};
use crossterm::event::KeyEvent;
use ratatui::{Terminal, backend::TestBackend, style::Color};

use crate::editor::PropertyList;
use crate::render::{Paging, snapshot};
use crate::tests::{editing_document, files};
use crate::{Browser, Document};

fn document(visible: bool) -> io::Result<Document> {
    let mut doc = editing_document("tomorrow")?;
    doc.tag_definitions = Config::from_yaml(&format!(
        "schema: 1\ntag-definitions:\n  review: {{color: '#123456', properties: {{priority: {{type: integer, inline: {visible}}}}}}}"
    )).map_err(io::Error::other)?.tag_definitions;
    doc.tags.insert(1, vec!["review".into()]);
    let rows = Arc::make_mut(&mut doc.properties)
        .get_mut(&1)
        .expect("properties");
    doc.edits.clear();
    for (i, (name, value, key)) in [
        ("base", "markdown.paragraph", "system.root.base"),
        ("tags", "#review", "system.root.tags"),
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
fn the_default_row_edits_the_declaration_and_clears_it_separately() {
    let value = Cell::new(None);
    let load = |_: &str| {
        let mut doc = document(true)?;
        if let Some(text) = value.get() {
            doc.tag_definitions
                .set_declaration_field(
                    "tag-definitions",
                    "review.priority",
                    DeclarationField::PropertyDefault,
                    text,
                )
                .map_err(io::Error::other)?;
        }
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    for key in [Down, KeyCode::Tab, Char('p')] {
        browser.key(key, 5, false, &load);
    }
    browser.select_inspector_path(&["system.property.default"], &load);
    for key in [Char('e'), Char('5')] {
        browser.key(key, 5, false, &load);
    }
    save(
        &mut browser,
        &load,
        (
            "tag-definitions",
            "review.priority",
            DeclarationField::PropertyDefault,
        ),
        |text| {
            assert_eq!(text, "5");
            value.set(Some("5"));
        },
    );
    assert!(
        snapshot(&browser, 100, 42)
            .0
            .join("\n")
            .contains("default: 5")
    );
    browser.handle_key(
        KeyEvent::from(Char('x')),
        &Paging::default(),
        &load,
        |target, text, _| {
            assert_eq!(
                target.kind.unset_declaration(),
                Some("system.property.default")
            );
            assert_eq!(target.original, "5");
            assert!(text.is_empty());
            value.set(None);
            let (sender, pending) = mpsc::channel();
            sender.send(Ok(None)).expect("live receiver");
            Ok(pending)
        },
    );
    assert!(browser.poll_save(&load));
    assert_eq!(value.get(), None);
}

#[test]
fn edit_inline_visibility_through_the_declaration_and_keep_it_open_after_hiding() {
    let visible = Cell::new(true);
    let load = |_: &str| document(visible.get());
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, KeyCode::Tab, Char('p')] {
        press(&mut browser, key);
    }
    select(&mut browser, "> ⚬ inline: true", &load);
    press(&mut browser, Char('e'));
    assert!(browser.typing());
    for key in [Char('x'), Backspace, Char('t')] {
        press(&mut browser, key);
    }
    browser.handle_key(
        KeyEvent::from(Enter),
        &Paging::default(),
        &load,
        |target, text, _| {
            assert!(matches!(
                target.kind,
                EditKind::Declaration {
                    field: DeclarationField::PropertyInline,
                    ..
                }
            ));
            assert_eq!(target.field, "review.priority");
            assert_eq!(target.entry, "tag-definitions");
            assert_eq!(target.original, "true");
            assert_eq!(text, "true");
            Err(io::Error::other("configuration changed"))
        },
    );
    let screen = |b: &Browser| snapshot(b, 90, 25).0.join("\n");
    assert!(screen(&browser).contains("configuration changed"));
    browser.refresh(files(None), &load);
    assert!(browser.typing());
    press(&mut browser, Esc);
    assert!(!browser.typing());
    assert!(screen(&browser).contains("> ⚬ inline: true"));
    press(&mut browser, Char('e'));
    press(&mut browser, KeyCode::Up);
    browser.handle_key(
        KeyEvent::from(Enter),
        &Paging::default(),
        &load,
        |target, draft, _| {
            assert_eq!(target.field, "review.priority");
            assert_eq!(draft, "false");
            visible.set(false);
            let (sender, pending) = mpsc::channel();
            sender.send(Ok(None)).expect("live receiver");
            Ok(pending)
        },
    );
    assert!(browser.poll_save(&load));
    let after = screen(&browser);
    assert!(
        after.contains("review.priority") && after.contains("> ⚬ inline: false"),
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

fn assert_border(b: &Browser, expected: Color) {
    let mut terminal = Terminal::new(TestBackend::new(90, 32)).expect("test terminal");
    terminal
        .draw(|frame| {
            crate::render::draw(frame, b);
        })
        .expect("draw inspector");
    let buffer = terminal.backend().buffer();
    let top = (0..32)
        .find(|&y| {
            (0..90)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .contains(" properties")
        })
        .expect("property window title");
    let right = (0..90)
        .find(|&x| buffer[(x, top)].symbol() == "┐")
        .expect("right corner");
    assert_eq!(buffer[(right, top)].fg, expected);
    assert_eq!(buffer[(right, top + 1)].symbol(), "│");
    assert_eq!(buffer[(right, top + 1)].fg, expected);
}

#[test]
fn following_an_action_switches_from_the_tag_border_to_magenta() {
    let load = |_: &str| {
        let mut doc = document(false)?;
        doc.tag_definitions.extend_format_metadata(
            [(
                "markdown.paragraph".into(),
                ardent_core::tags::FormatTag::default(),
            )]
            .into(),
        );
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    for key in [Down, Char('p'), Char('t')] {
        browser.key(key, 5, false, &load);
    }
    assert_border(&browser, Color::LightBlue);
    select(&mut browser, "> ▸ actions:", &load);
    browser.key(Right, 5, false, &load);
    for (verb, list) in [("set-property", "property"), ("create-node", "child-type")] {
        select(&mut browser, &format!("> ├─▸ @{verb}"), &load);
        browser.key(Char('p'), 5, false, &load);
        assert_border(&browser, Color::Magenta);
        let screen = snapshot(&browser, 90, 32).0.join("\n");
        assert!(
            screen.contains(&format!("┌─@{verb} properties─")),
            "{screen}"
        );
        assert!(screen.contains(&format!("name: {verb}")), "{screen}");
        assert!(
            screen
                .lines()
                .any(|line| line.contains("base: @system.action ")),
            "{screen}"
        );
        assert!(screen.contains("arguments:"), "{screen}");
        browser.key(Char('t'), 5, false, &load);
        let tag = snapshot(&browser, 90, 32).0.join("\n");
        assert!(tag.contains("┌─@system.action properties─"), "{tag}");
        browser.key(Esc, 5, false, &load);
        select(&mut browser, "> ▸ arguments:", &load);
        browser.key(Right, 5, false, &load);
        browser.key(Down, 5, false, &load);
        browser.key(Char('p'), 5, false, &load);
        let property = snapshot(&browser, 90, 32).0.join("\n");
        assert!(
            property.contains(&format!("┌─{list} properties─"))
                && property.contains("allowed-values:")
                && property.contains("required: true"),
            "{property}"
        );
        browser.key(Esc, 5, false, &load);
        browser.key(Esc, 5, false, &load);
        assert_border(&browser, Color::LightBlue);
    }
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
    browser.select_inspector_path(&["review.priority"], &load);
    press(&mut browser, Char('p'));
    browser.select_inspector_path(&["system.property.inline"], &load);
    assert_border(&browser, Color::Yellow);
    press(&mut browser, Char('e'));
    assert!(browser.typing());
    assert_border(&browser, Color::Yellow);
    press(&mut browser, Esc);
    assert_border(&browser, Color::Yellow);
    assert!(
        snapshot(&browser, 90, 32)
            .0
            .iter()
            .any(|line| line.contains("> ⚬ inline: false"))
    );
    press(&mut browser, Char('p'));
    select(&mut browser, "> ⚬ inline: false", &load);
    press(&mut browser, Char('e'));
    assert!(!browser.typing());
}

fn save(
    browser: &mut Browser,
    load: &impl Fn(&str) -> io::Result<Document>,
    expected: (&str, &str, DeclarationField),
    apply: impl FnOnce(&str),
) {
    browser.handle_key(
        KeyEvent::from(Enter),
        &Paging::default(),
        load,
        |target, text, _| {
            assert_eq!(
                (target.entry.as_str(), target.field.as_str()),
                (expected.0, expected.1)
            );
            assert!(
                matches!(target.kind, EditKind::Declaration {field, ..} if field == expected.2)
            );
            apply(text);
            let (sender, pending) = mpsc::channel();
            sender.send(Ok(None)).expect("live receiver");
            Ok(pending)
        },
    );
    assert!(browser.poll_save(load));
}

#[test]
fn edit_missing_descriptions_and_preview_a_tag_color_before_save_or_cancel() -> io::Result<()> {
    use std::cell::RefCell;

    let definitions = RefCell::new(Config::from_yaml(
        "schema: 1\ntag-definitions:\n  issue: {color: '#456789', properties: {priority: integer}}\n  review: {tags: [issue], color: '#123456'}",
    ).map_err(io::Error::other)?.tag_definitions);
    let load = |_: &str| {
        let mut doc = document(false)?;
        doc.tag_definitions = definitions.borrow().clone();
        doc.declarations.insert((1, 2), "issue.priority".into());
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key: KeyCode| b.key(key, 5, false, &load);
    for key in [Down, Char('p'), Down, Right, Down, Char('t')] {
        press(&mut browser, key);
    }
    select(&mut browser, "> ⚬ description:", &load);
    press(&mut browser, Char('e'));
    for ch in "Reviews".chars() {
        press(&mut browser, Char(ch));
    }
    let store = |id: &str, field, text: &str| {
        definitions
            .borrow_mut()
            .set_declaration_field("tag-definitions", id, field, text)
            .expect("valid test edit")
    };
    save(
        &mut browser,
        &load,
        (
            "tag-definitions",
            "review",
            DeclarationField::TagDescription,
        ),
        |value| store("review", DeclarationField::TagDescription, value),
    );
    assert!(
        snapshot(&browser, 90, 32)
            .0
            .join("\n")
            .contains("> ⚬ description: Reviews")
    );

    select(&mut browser, "> ⚬ color:", &load);
    let preview = |browser: &Browser, expected: Color| {
        let mut terminal = Terminal::new(TestBackend::new(90, 32)).expect("test terminal");
        terminal
            .draw(|frame| {
                crate::render::draw(frame, browser);
            })
            .expect("draw test frame");
        let buffer = terminal.backend().buffer();
        let swatch = buffer
            .content()
            .iter()
            .position(|cell| cell.symbol() == "■")
            .expect("preview swatch");
        assert_eq!(buffer.content()[swatch].fg, expected);
        assert_eq!(buffer.content()[swatch + 2].symbol(), "#");
        assert_eq!(buffer.content()[swatch + 2].fg, expected);
    };
    press(&mut browser, Char('e'));
    for _ in 0..7 {
        press(&mut browser, Backspace);
    }
    for ch in "#ab12cd".chars() {
        press(&mut browser, Char(ch));
    }
    preview(&browser, Color::Rgb(0xab, 0x12, 0xcd));
    press(&mut browser, Esc);
    preview(&browser, Color::Rgb(0x12, 0x34, 0x56));

    browser.select_inspector_path(&["issue.priority"], &load);
    press(&mut browser, Char('p'));
    select(&mut browser, "> ⚬ description:", &load);
    let screen = snapshot(&browser, 90, 32).0.join("\n");
    assert!(!screen.contains("Project declaration"));
    assert!(!screen.contains("Editing changes every use"));
    press(&mut browser, Char('e'));
    press(&mut browser, Char('A'));
    save(
        &mut browser,
        &load,
        (
            "tag-definitions",
            "issue.priority",
            DeclarationField::PropertyDescription,
        ),
        |value| {
            store(
                "issue.priority",
                DeclarationField::PropertyDescription,
                value,
            )
        },
    );
    assert!(
        snapshot(&browser, 90, 32)
            .0
            .join("\n")
            .contains("> ⚬ description: A")
    );
    press(&mut browser, Char('e'));
    press(&mut browser, Backspace);
    save(
        &mut browser,
        &load,
        (
            "tag-definitions",
            "issue.priority",
            DeclarationField::PropertyDescription,
        ),
        |value| {
            store(
                "issue.priority",
                DeclarationField::PropertyDescription,
                value,
            )
        },
    );
    press(&mut browser, Char('e'));
    assert!(browser.typing());
    Ok(())
}

#[test]
fn edit_format_default_without_a_declaration_hint() {
    use ardent_core::tags::FormatTag;
    use std::cell::RefCell;
    let mut defs = Config::from_yaml("schema: 1\nformats: {rust: {}}")
        .expect("configuration")
        .tag_definitions;
    defs.extend_format_metadata(
        [(
            "rust.params".into(),
            FormatTag {
                show_when_empty: Some(false),
                ..Default::default()
            },
        )]
        .into(),
    );
    let defs = RefCell::new(defs);
    let load = |_: &str| {
        let mut doc = document(false)?;
        doc.tag_definitions = defs.borrow().clone();
        doc.outline.nodes[1].type_tag = "rust.params".into();
        Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("properties")[0]
            .value = "rust.params".into();
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, Char('p'), Char('t')] {
        press(&mut browser, key);
    }
    select(&mut browser, "> ⚬ show-when-empty:", &load);
    let screen = |b: &Browser| snapshot(b, 90, 32).0.join("\n");
    let before = screen(&browser);
    assert!(before.contains("> ⚬ show-when-empty: false"));
    assert!(!before.contains("Format default"));
    assert!(!before.contains("Editing sets"));
    press(&mut browser, Char('e'));
    press(&mut browser, Down);
    save(
        &mut browser,
        &load,
        (
            "tag-extensions",
            "rust.params",
            DeclarationField::TagShowWhenEmpty,
        ),
        |value| {
            defs.borrow_mut()
                .set_declaration_field(
                    "tag-extensions",
                    "rust.params",
                    DeclarationField::TagShowWhenEmpty,
                    value,
                )
                .expect("set project default");
        },
    );
    assert!(screen(&browser).contains("> ⚬ show-when-empty: true"));
    assert!(!screen(&browser).contains("Project default"));
    browser.handle_key(
        KeyEvent::from(Char('x')),
        &Paging::default(),
        &load,
        |target, text, _| {
            assert_eq!(text, "");
            defs.borrow_mut()
                .set_declaration_field(
                    &target.entry,
                    &target.field,
                    DeclarationField::TagShowWhenEmpty,
                    text,
                )
                .map_err(io::Error::other)?;
            let (sender, pending) = mpsc::channel();
            sender.send(Ok(None)).expect("live receiver");
            Ok(pending)
        },
    );
    assert!(browser.poll_save(&load));
    assert!(screen(&browser).contains("> ⚬ show-when-empty: false"));
}

#[test]
fn edit_a_declared_child_default_and_follow_the_scope_border_through_refresh() -> io::Result<()> {
    use ardent_core::tags::ValueType;
    use std::cell::RefCell;

    let tag_without_children = "schema: 1
tag-definitions:
  review:
    color: '#123456'
    properties: {priority: integer}";
    let tag = format!(
        "{tag_without_children}\n    children: [params]\n    child-defaults: {{params: {{review.priority: 2, system.root.description: note}}}}"
    );
    let definitions = RefCell::new(
        Config::from_yaml(&tag)
            .map_err(io::Error::other)?
            .tag_definitions,
    );
    let load = |_: &str| {
        let mut doc = document(false)?;
        doc.tag_definitions = definitions.borrow().clone();
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    press(&mut browser, Down);
    press(&mut browser, Char('p'));
    assert_border(&browser, Color::Cyan);
    for key in [Down, Right, Down, Char('t')] {
        press(&mut browser, key);
    }
    assert_border(&browser, Color::LightBlue);
    browser.select_inspector_path(&["system.tag.children"], &load);
    press(&mut browser, Char('p'));
    assert!(
        snapshot(&browser, 90, 32)
            .0
            .join("\n")
            .contains("⁘system.tag.children properties")
    );
    press(&mut browser, Esc);
    press(&mut browser, Right);
    select(&mut browser, "> └─▸ params", &load);
    press(&mut browser, Char('p'));
    assert!(
        snapshot(&browser, 90, 32)
            .0
            .join("\n")
            .contains("┌─#review → params properties─")
    );
    assert!(
        snapshot(&browser, 90, 32)
            .0
            .join("\n")
            .contains("base: #system.node")
    );
    assert_border(&browser, Color::LightBlue);
    select(&mut browser, "> ⚬ description: note", &load);
    browser.handle_key(KeyEvent::from(Char('x')), &Paging::default(), &load, |target, text, _| {
        assert!(text.is_empty());
        assert!(matches!(target.kind.writer(), EditKind::ChildDefault { local: Some(previous), .. } if previous == "note"));
        assert_eq!(target.kind.unset_declaration(), Some("system.root.description"));
        definitions.borrow_mut().unset_child_default("review", "params", "system.root.description").map_err(io::Error::other)?;
        let (sender, pending) = mpsc::channel();
        sender.send(Ok(None)).expect("live receiver");
        Ok(pending)
    });
    assert!(browser.poll_save(&load));
    assert!(
        !snapshot(&browser, 90, 32)
            .0
            .join("\n")
            .contains("description: note")
    );
    select(&mut browser, "> ⚬ priority: 2", &load);
    press(&mut browser, Char('e'));
    press(&mut browser, Backspace);
    press(&mut browser, Char('7'));
    assert_border(&browser, Color::LightBlue);
    browser.handle_key(KeyEvent::from(Enter), &Paging::default(), &load, |target, text, _| {
        assert_eq!(target.entry, "tag-definitions");
        assert_eq!(target.field, "review.priority");
        assert_eq!(target.original, "2");
        assert!(matches!(&target.kind, EditKind::ChildDefault {owner, child, declaration: ValueType::Integer, local: Some(previous)}
            if owner == "review" && child == "params" && previous == "2"));
        definitions.borrow_mut().set_child_default("review", "params", "review.priority", text).map_err(io::Error::other)?;
        let (sender, pending) = mpsc::channel();
        sender.send(Ok(None)).expect("live receiver");
        Ok(pending)
    });
    assert!(browser.poll_save(&load));
    assert!(
        snapshot(&browser, 90, 32)
            .0
            .join("\n")
            .contains("> ⚬ priority: 7")
    );
    assert_border(&browser, Color::LightBlue);
    press(&mut browser, Char('p'));
    assert_border(&browser, Color::Yellow);
    select(&mut browser, "> ⚬ inline:", &load);
    press(&mut browser, Char('e'));
    assert!(browser.typing());
    assert_border(&browser, Color::Yellow);
    for _ in 0..3 {
        press(&mut browser, Esc);
    }
    assert!(
        snapshot(&browser, 90, 32)
            .0
            .join("\n")
            .contains("> └─▸ params")
    );
    assert_border(&browser, Color::LightBlue);
    press(&mut browser, Right);
    select(&mut browser, ">   └─⚬ priority: 7", &load);
    press(&mut browser, Char('e'));
    assert!(browser.typing());
    definitions.replace(
        Config::from_yaml(tag_without_children)
            .map_err(io::Error::other)?
            .tag_definitions,
    );
    browser.refresh(files(None), &load);
    assert!(!browser.typing());
    assert!(
        snapshot(&browser, 90, 32)
            .0
            .join("\n")
            .contains("no longer available")
    );
    Ok(())
}

fn unflushed_edit() -> SaveError {
    SaveError::DirectorySync {
        node_path: None,
        error: DirectorySync {
            directory: PublishedDirectory::capture(std::path::Path::new(".")).expect("directory"),
            source: io::Error::other("busy"),
        },
    }
}

fn retry_directory_sync(browser: &mut Browser, load: &impl Fn(&str) -> io::Result<Document>) {
    assert!(browser.poll_save(load));
    browser.key(Char('!'), 5, false, load);
    browser.handle_key(
        Enter.into(),
        &Paging::default(),
        load,
        |target, value, _| {
            assert!(matches!(target.kind, EditKind::SyncDirectory(_)));
            assert!(value.is_empty());
            let (sender, pending) = mpsc::channel();
            sender.send(Ok(None)).expect("live receiver");
            Ok(pending)
        },
    );
    assert!(browser.poll_save(load));
}

#[test]
fn add_a_node_property_from_an_inherited_row_and_focus_its_saved_declaration() {
    let saved = Cell::new(false);
    let show_inherited = Cell::new(true);
    let load = |_: &str| {
        let mut doc = document(false)?;
        if !show_inherited.get() {
            Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("fields")
                .pop();
            doc.declarations.remove(&(1, 2));
        }
        if saved.get() {
            doc.tag_entries.insert(1, "abc".into());
            let rows = Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("fields");
            doc.declarations
                .insert((1, rows.len()), "self:abc.priority".into());
            rows.push(Property {
                name: "priority".into(),
                value: String::new(),
                inline: false,
            });
        }
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, Char('p')] {
        press(&mut browser, key);
    }
    browser.select_inspector_path(&["review.priority"], &load);
    press(&mut browser, Char('o'));
    let draft = snapshot(&browser, 110, 50).0.join("\n");
    assert!(
        draft.find("priority: 7").expect("inherited row")
            < draft.find("system.root.name:").expect("new declaration")
    );
    press(&mut browser, Esc);
    assert!(!browser.typing());
    assert!(
        snapshot(&browser, 110, 50)
            .0
            .join("\n")
            .contains("> ⚬ priority: 7")
    );
    press(&mut browser, Char('o'));
    for key in "priority"
        .chars()
        .map(Char)
        .chain([Enter, Down, Down, Enter])
    {
        press(&mut browser, key);
    }
    show_inherited.set(false);
    browser.refresh(files(None), &load);
    assert!(browser.typing());
    show_inherited.set(true);
    assert!(
        snapshot(&browser, 110, 50)
            .0
            .join("\n")
            .contains("system.property.type: Integer")
    );
    press(&mut browser, Down);
    press(&mut browser, Enter);
    press(&mut browser, Char('3'));
    press(&mut browser, Enter);
    browser.handle_key(KeyEvent::from(Enter), &Paging::default(), &load, |target, _, _| {
        assert_eq!(target.plugin, TAG_VIEW);
        assert!(target.entry.is_empty());
        assert_eq!(target.field, "priority");
        assert_eq!(target.row_name, "priority");
        let EditKind::AddProperty { owner: PropertyOwner::Node { fingerprint, .. }, member } = &target.kind else {
            unreachable!("the concrete node owns the declaration")
        };
        assert_eq!(fingerprint, &load("")?.outline.nodes[1].fingerprint);
        assert!(matches!(member, MemberDefinition::Detailed { kind, allowed_values: Some(values), .. } if kind.kind() == ValueType::Integer && values.len() == 1));
        saved.set(true);
        let (sender, pending) = mpsc::channel();
        sender.send(Err(unflushed_edit())).expect("live receiver");
        Ok(pending)
    });
    retry_directory_sync(&mut browser, &load);
    let cursor = browser.property_cursor().expect("viewer");
    assert_eq!(cursor.folds.selected, ["self:abc.priority"]);
    let after = snapshot(&browser, 110, 50).0.join("\n");
    assert!(
        after.find("priority: 7").expect("inherited")
            < after.find("> ⚬ priority:").expect("saved local row")
    );
}

#[test]
fn the_property_name_picker_creates_first_or_copies_a_project_definition() -> io::Result<()> {
    use ratatui::backend::Backend;
    let load = |_: &str| {
        let mut doc = document(false)?;
        doc.tag_definitions = Config::from_yaml(
            "schema: 1\ntag-definitions:\n  review: {}\n  severity: {base: system.property, fields: {system.property.type: Integer, system.property.inline: true}}",
        ).map_err(io::Error::other)?.tag_definitions;
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.property_editor = ardent_core::config::PropertyEditor::Vim;
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, Char('p'), Char('o'), Enter] {
        press(&mut browser, key);
    }
    let mut terminal = Terminal::new(TestBackend::new(110, 50)).expect("test terminal");
    terminal
        .draw(|frame| {
            crate::render::draw(frame, &browser);
        })
        .expect("draw the name input");
    let position = terminal
        .backend_mut()
        .get_cursor_position()
        .expect("visible caret");
    let buffer = terminal.backend().buffer();
    let before_caret: String = (0..position.x)
        .map(|x| buffer[(x, position.y)].symbol())
        .collect();
    assert!(before_caret.ends_with("name: "), "{before_caret:?}");
    assert_eq!(buffer[position].symbol(), " ");
    for key in [Char('x'), KeyCode::Left, Char('s'), KeyCode::Delete] {
        press(&mut browser, key);
    }
    let frame = snapshot(&browser, 110, 50).0.join("\n");
    assert!(
        frame.find("Create #s").expect("new property")
            < frame.find("#severity").expect("project property")
    );
    press(&mut browser, Enter);
    assert!(
        snapshot(&browser, 110, 50)
            .0
            .join("\n")
            .contains("system.property.type")
    );
    press(&mut browser, Esc);
    press(&mut browser, Char('o'));
    for key in "se".chars().map(Char).chain([Down]) {
        press(&mut browser, key);
    }
    let saved = Cell::new(false);
    browser.handle_key(
        KeyEvent::from(Enter),
        &Paging::default(),
        &load,
        |target, _, _| {
            assert_eq!(target.field, "severity");
            let EditKind::AddProperty {
                owner: PropertyOwner::Node { .. },
                member,
            } = &target.kind
            else {
                unreachable!("selected project property copied to the node")
            };
            let def = member.property_definition();
            assert_eq!(def.kind(), Some(ValueType::Integer));
            assert!(def.inline);
            saved.set(true);
            let (sender, pending) = mpsc::channel();
            sender.send(Ok(None)).expect("live receiver");
            Ok(pending)
        },
    );
    assert!(saved.get());
    Ok(())
}

#[test]
fn cancelling_catalog_lookup_discards_its_buffered_keys() -> io::Result<()> {
    use std::time::{Duration, Instant};
    let load = |_: &str| {
        let mut doc = document(false)?;
        doc.property_catalog = Some(Arc::new(|_| Ok(Default::default())));
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    for key in [
        Down,
        Char('p'),
        Char('o'),
        Char('a'),
        Enter,
        Esc,
        Char('o'),
        Char('b'),
    ] {
        browser.key(key, 5, false, &load);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    let queued = loop {
        if let Some(keys) = browser.poll_property_catalog() {
            break keys;
        }
        assert!(
            Instant::now() < deadline,
            "second property lookup timed out"
        );
        std::thread::yield_now();
    };
    assert_eq!(queued, [KeyEvent::from(Char('b'))]);
    Ok(())
}

#[test]
fn vim_declaration_preserves_text_on_escape_and_starts_each_blank_option_in_insert() {
    use ardent_core::config::PropertyEditor;

    let load = |_: &str| document(false);
    let mut browser = Browser::new(files(None));
    browser.property_editor = PropertyEditor::Vim;
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, Char('p'), Char('o'), Char('n'), Esc] {
        press(&mut browser, key);
    }
    assert!(!browser.typing());
    for key in [
        Char('o'),
        Char('m'),
        Enter,
        Enter,
        Down,
        Enter,
        Char('x'),
        Esc,
        Enter,
        Char('y'),
    ] {
        press(&mut browser, key);
    }
    let frame = snapshot(&browser, 110, 50).0.join("\n");
    for expected in [
        "system.root.name: m",
        "allowed value: x",
        "allowed value: y",
        "INSERT",
    ] {
        assert!(frame.contains(expected), "{frame}");
    }
    press(&mut browser, Esc);
    assert!(browser.typing());
    press(&mut browser, Esc);
    assert!(!browser.typing());
}

#[test]
fn creating_numeric_choices_rejects_equivalent_spellings_and_preserves_the_draft() {
    let load = |_: &str| document(false);
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [
        Down,
        Char('p'),
        Char('o'),
        Char('n'),
        Enter,
        Down,
        Down,
        Down,
        Enter,
        Down,
        Enter,
        Char('1'),
        Enter,
    ] {
        press(&mut browser, key);
    }
    for key in "1.0".chars().map(Char).chain([Enter]) {
        press(&mut browser, key);
    }
    let frame = snapshot(&browser, 110, 50).0.join("\n");
    assert!(frame.contains("already in the list"), "{frame}");
    let form = browser
        .property_cursor()
        .expect("viewer")
        .draft
        .as_ref()
        .expect("open form");
    assert_eq!(
        form.declaration_rows()
            .expect("declaration")
            .iter()
            .filter(|(label, value)| *label == "allowed value" && value == "1")
            .count(),
        1
    );
}

#[test]
fn inspect_the_type_and_base_of_a_provider_property() -> io::Result<()> {
    use ardent_core::tags::{FormatTag, PropertyDefinition};
    let load = |_: &str| {
        let mut doc = document(true)?;
        let base = "calendar.day-property";
        let mut ty = FormatTag::value_type(Some(base.into()), vec!["date".into()], &[]);
        ty.value_plugin = Some("calendar".into());
        let prototype = FormatTag {
            type_tag: Some("system.property".into()),
            is_node: false,
            value_plugin: Some("calendar".into()),
            ..Default::default()
        };
        doc.tag_definitions
            .extend_format_metadata([("calendar.Day".into(), ty), (base.into(), prototype)].into());
        doc.property_definitions.insert(
            "review.priority".into(),
            PropertyDefinition::new("calendar.Day", true),
        );
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    for key in [Down, KeyCode::Tab, Char('p')] {
        browser.key(key, 5, false, &load);
    }
    let screen = |b: &Browser| snapshot(b, 110, 50).0.join("\n");
    let fields = screen(&browser);
    assert!(
        fields.contains("base: #calendar.day-property") && fields.contains("type: #calendar.Day"),
        "{fields}"
    );
    browser.select_inspector_path(&["system.property.type"], &load);
    browser.key(Char('t'), 5, false, &load);
    let ty = screen(&browser);
    assert!(
        ty.contains("#calendar.Day properties")
            && ty.contains("base: #system.type")
            && ty.contains("property-base: #calendar.day-property"),
        "{ty}"
    );
    browser.select_inspector_path(&["system.type.property-base"], &load);
    browser.key(Char('t'), 5, false, &load);
    assert!(screen(&browser).contains("#calendar.day-property properties"));
    Ok(())
}

#[test]
fn create_a_provider_property_from_the_type_picker() {
    use ardent_core::tags::FormatTag;
    let load = |_: &str| {
        let mut doc = document(false)?;
        let mut ty = FormatTag::value_type(None, vec!["date".into()], &[]);
        ty.value_plugin = Some("calendar".into());
        doc.tag_definitions
            .extend_format_metadata([("calendar.Day".into(), ty)].into());
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    for key in [
        Down,
        Char('p'),
        Char('o'),
        Char('p'),
        Enter,
        KeyCode::End,
        KeyCode::Up,
    ] {
        browser.key(key, 5, false, &load);
    }
    let submitted = Cell::new(false);
    browser.handle_key(KeyEvent::from(Enter), &Paging::default(), &load, |target, _, _| {
        assert!(matches!(&target.kind, EditKind::AddProperty { member, .. }
            if member.property_definition().kind() == ValueType::from_member_type_name("calendar.Day")));
        submitted.set(true);
        Err(io::Error::other("keep the draft open"))
    });
    assert!(submitted.get());
}

#[test]
fn list_creation_asks_for_a_scalar_item_type_before_its_restriction() {
    let load = |_: &str| document(false);
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, Char('p'), Char('o'), Char('p'), Enter, KeyCode::End] {
        press(&mut browser, key);
    }
    let choices = |b: &Browser| {
        b.property_cursor()
            .expect("viewer")
            .draft
            .as_ref()
            .expect("creation draft")
            .value_choices()
            .expect("type picker")
            .values()
            .to_vec()
    };
    let scalars = ["String", "Boolean", "Integer", "Number", "Tag", "Reference"];
    assert_eq!(choices(&browser), [scalars.as_slice(), &["List"]].concat());
    press(&mut browser, Enter);
    assert_eq!(choices(&browser), scalars);
    assert!(
        snapshot(&browser, 110, 50)
            .0
            .join("\n")
            .contains("item type:")
    );
    press(&mut browser, KeyCode::End);
    press(&mut browser, Enter);
    assert_eq!(
        choices(&browser),
        ["Unrestricted", "Fixed options", "Target tag"]
    );
    let submitted = Cell::new(false);
    browser.handle_key(
        KeyEvent::from(Enter),
        &Paging::default(),
        &load,
        |target, _, _| {
            assert!(matches!(&target.kind, EditKind::AddProperty { member, .. }
            if member.property_definition().kind() == Some(ValueType::ReferenceList)));
            submitted.set(true);
            Err(io::Error::other("keep the draft open"))
        },
    );
    assert!(submitted.get());
}

#[test]
fn node_property_title_uses_its_owners_current_name() -> io::Result<()> {
    let owner = Cell::new("parse");
    let load = |_: &str| {
        let mut doc = document(false)?;
        doc.tag_entries.insert(1, "abc".into());
        let rows = Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("fields");
        for (key, name, value) in [
            ("system.root.name", "name", owner.get()),
            ("self:abc.review-note", "review-note", ""),
        ] {
            doc.declarations.insert((1, rows.len()), key.into());
            rows.push(Property {
                name: name.into(),
                value: value.into(),
                inline: false,
            });
        }
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    browser.key(Down, 5, false, &load);
    browser.key(Char('p'), 5, false, &load);
    browser.select_inspector_path(&["self:abc.review-note"], &load);
    browser.key(Char('p'), 5, false, &load);
    let screen = |browser: &Browser| snapshot(browser, 90, 32).0.join("\n");
    assert!(screen(&browser).contains("⁘parse.review-note properties"));
    owner.set("parse_input");
    browser.refresh(files(None), &load);
    assert!(screen(&browser).contains("⁘parse_input.review-note properties"));
    Ok(())
}

#[test]
fn nested_tag_draft_can_target_another_formats_tag_and_final_closes_only_its_owner() {
    let saved = Cell::new(false);
    let load = |_: &str| {
        let mut doc = document(false)?;
        let rows = Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("fields");
        doc.declarations
            .insert((1, rows.len()), "system.tag.final".into());
        rows.push(Property {
            name: "final".into(),
            value: "true".into(),
            inline: false,
        });
        if saved.get() {
            doc.tag_definitions
                .extend_format_metadata([("rust.fn".into(), Default::default())].into());
            doc.tag_definitions
                .add_property(
                    "review",
                    "next",
                    MemberDefinition::draft(
                        DeclaredType::from(ValueType::Reference)
                            .with_target_tag("rust.fn")
                            .expect("reference type"),
                        None,
                    ),
                )
                .map_err(io::Error::other)?;
        }
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, Char('p'), Char('o')] {
        press(&mut browser, key);
    }
    assert!(!browser.typing());
    assert!(
        snapshot(&browser, 110, 50)
            .0
            .join("\n")
            .contains("is final")
    );
    press(&mut browser, Esc);
    if browser.property_cursor().is_none() {
        press(&mut browser, Char('p'));
    }
    browser.select_inspector_path(&["system.root.tags"], &load);
    press(&mut browser, Right);
    browser.select_inspector_path(&["system.root.tags", "review"], &load);
    press(&mut browser, Char('t'));
    press(&mut browser, Char('o'));
    assert!(browser.typing());
    for key in "next".chars().map(Char).chain([
        Enter,
        Down,
        Down,
        Down,
        Down,
        Down,
        Enter,
        KeyCode::End,
        Enter,
    ]) {
        press(&mut browser, key);
    }
    for ch in "rust.fn".chars() {
        press(&mut browser, Char(ch));
    }
    browser.handle_key(
        KeyEvent::from(Enter),
        &Paging::default(),
        &load,
        |target, _, _| {
            assert!(matches!(&target.kind, EditKind::AddProperty {
            owner: PropertyOwner::Tag(tag), member
        } if tag == "review" && member.target_tag() == Some("rust.fn")));
            assert_eq!(target.field, "next");
            Err(io::Error::other("review already declares next"))
        },
    );
    assert!(
        snapshot(&browser, 110, 50)
            .0
            .join("\n")
            .contains("review already declares next")
    );
    browser.handle_key(
        KeyEvent::from(Enter),
        &Paging::default(),
        &load,
        |_, _, _| {
            saved.set(true);
            let (sender, pending) = mpsc::channel();
            sender.send(Ok(None)).expect("live receiver");
            Ok(pending)
        },
    );
    assert!(browser.poll_save(&load));
    let entry = browser
        .property_cursor()
        .expect("viewer")
        .inspections
        .last()
        .expect("nested tag");
    assert_eq!(entry.folds.selected, ["review.next"]);
    let after = snapshot(&browser, 110, 50).0.join("\n");
    assert!(
        after.find("priority:").expect("previous declaration")
            < after.find("> ⚬ next:").expect("new declaration")
    );
}

#[test]
fn edit_an_existing_noninheriting_field_on_a_final_tag_and_inspect_its_reference_constraint() {
    use ardent_core::view::FieldValue;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let attempts = Arc::new(AtomicUsize::new(0));
    let cleared = Cell::new(false);
    let load = |_: &str| {
        let mut doc = document(false)?;
        let own = if cleared.get() {
            "{}\n    owned-empty: [audit.private]"
        } else {
            "{audit.private: true}"
        };
        let config = format!(
            "schema: 1
tag-definitions:
  audit:
    color: '#112233'
    properties:
      team: string
      private: {{type: boolean, inherit-value: false}}
    fields: {{audit.team: core, audit.private: true}}
  review:
    color: '#445566'
    tags: [audit]
    final: true
    fields: {own}
    properties:
      next: {{type: reference, target-tag: review}}"
        );
        doc.tag_definitions = Config::from_yaml(&config)
            .map_err(io::Error::other)?
            .tag_definitions;
        let attempts = attempts.clone();
        doc.reference_choices = crate::ReferenceChoices::new(move |definition| {
            assert_eq!(definition.value_type.target_tag(), Some("review"));
            if matches!(attempts.fetch_add(1, Ordering::Relaxed), 0 | 2) {
                return Ok(vec![FieldValue::Text("@[notes.md]".into())]);
            }
            Err(io::Error::other("Reference targets could not be loaded"))
        });
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, Char('p'), Down, Right, Down, Char('t')] {
        press(&mut browser, key);
    }
    let screen = |b: &Browser| snapshot(b, 115, 56).0.join("\n");
    assert!(screen(&browser).contains("team: core"));
    browser.select_inspector_path(&["audit.private"], &load);
    assert!(screen(&browser).contains("> ⚬ private: true"));
    browser.handle_key(KeyEvent::from(Char('x')), &Paging::default(), &load, |target, text, _| {
        assert_eq!(target.plugin, TAG_VIEW);
        assert_eq!(target.entry, "tag-definitions");
        assert_eq!(target.field, "audit.private");
        assert_eq!(target.row_name, "audit.private");
        assert_eq!(target.original, "true");
        assert!(matches!(target.kind.writer(), EditKind::TagField {owner, local: Some(DeclarationValue::Flag(true)), ..} if owner == "review"));
        assert_eq!(target.kind.unset_declaration(), Some("audit.private"));
        assert_eq!(text, "");
        cleared.set(true);
        let (sender, pending) = mpsc::channel();
        sender.send(Ok(None)).expect("live receiver");
        Ok(pending)
    });
    assert!(browser.poll_save(&load));
    assert!(!screen(&browser).contains("private: false"));
    assert!(!screen(&browser).contains("private: true"));

    browser.select_inspector_path(&["review.next"], &load);
    press(&mut browser, Char('p'));
    browser.select_inspector_path(&["system.property.type"], &load);
    press(&mut browser, Right);
    let declaration = screen(&browser);
    assert!(declaration.contains("target-tag: review"), "{declaration}");
    browser.select_inspector_path(&["system.property.allowed-values"], &load);
    press(&mut browser, Char('e'));
    assert!(!browser.typing());
    press(&mut browser, Right);
    assert_eq!(attempts.load(Ordering::Relaxed), 0);
    press(&mut browser, Char('a'));
    let append = browser
        .property_cursor()
        .expect("viewer")
        .draft
        .as_ref()
        .expect("reference item");
    assert_eq!(
        append.value_choices().expect("eligible items").values(),
        ["@[notes.md]"]
    );
    assert_eq!(attempts.load(Ordering::Relaxed), 1);
    press(&mut browser, Esc);
    press(&mut browser, Esc);
    press(&mut browser, Char('e'));
    assert!(!browser.typing());
    assert!(screen(&browser).contains("Reference targets could not be loaded"));
    assert_eq!(attempts.load(Ordering::Relaxed), 2);
    press(&mut browser, Char('e'));
    let choices = browser
        .property_cursor()
        .expect("viewer")
        .draft
        .as_ref()
        .expect("reference editor")
        .value_choices()
        .expect("eligible references")
        .values();
    assert_eq!(choices, ["@[notes.md]"]);
    let _ = screen(&browser);
    assert_eq!(attempts.load(Ordering::Relaxed), 3);
    browser.refresh(files(None), &load);
    assert!(!browser.typing());
    assert!(screen(&browser).contains("Reference targets could not be loaded"));
    assert_eq!(attempts.load(Ordering::Relaxed), 4);
}

#[test]
fn integer_and_list_item_bounds_use_the_declarations_writer() -> io::Result<()> {
    for (key, kind) in [
        ("review.limit", ValueType::Integer),
        ("self:entry.limit", ValueType::Integer),
        ("self:entry.limit", ValueType::IntegerList),
    ] {
        let local = key.starts_with("self:");
        let min = kind.setting_fields()[0];
        let configured = kind.with_setting(min, "-5").map_err(io::Error::other)?;
        let saved_kind = Cell::new(configured);
        let load = |_: &str| {
            let member = MemberDefinition::Type(saved_kind.get());
            let mut doc = document(false)?;
            let field = if local { "self.limit" } else { key };
            let node = &doc.outline.nodes[1];
            doc.edits.insert(
                (1, 2),
                EditTarget {
                    kind: EditKind::UnsetTag {
                        label_formula: None,
                        type_tag: node.type_tag.clone(),
                        declaration: saved_kind.get(),
                        fingerprint: node.fingerprint.clone(),
                    },
                    file: "notes.md".into(),
                    node: node.path.clone(),
                    plugin: TAG_VIEW.into(),
                    entry: "entry".into(),
                    row_name: field.into(),
                    field: field.into(),
                    original: String::new(),
                },
            );
            if local {
                doc.tag_entries.insert(1, "entry".into());
                doc.local_members.insert(
                    "entry".into(),
                    (1, [("limit".into(), member.clone())].into_iter().collect()),
                );
            } else {
                doc.tag_definitions
                    .add_property("review", "limit", member.clone())
                    .map_err(io::Error::other)?;
            }
            doc.property_definitions
                .insert(key.into(), member.property_definition());
            doc.declarations.insert((1, 2), key.into());
            Ok(doc)
        };
        for (setting, action, expected) in [
            (min, Char('x'), ""),
            (kind.setting_fields()[1], Char('e'), "9"),
        ] {
            saved_kind.set(configured);
            let mut browser = Browser::new(files(None));
            browser.enter(&load);
            for key in [Down, Char('p')] {
                browser.key(key, 5, false, &load);
            }
            browser.select_inspector_path(&[key], &load);
            browser.key(Char('p'), 5, false, &load);
            browser.select_inspector_path(&["system.property.type"], &load);
            browser.key(Right, 5, false, &load);
            let screen = snapshot(&browser, 110, 50).0.join("\n");
            assert!(
                screen.contains(&format!("type: {}", kind.type_name()))
                    && screen.contains("min: -5")
                    && screen.contains("max:"),
                "{screen}"
            );
            browser.select_inspector_path(&["system.property.type", setting.name], &load);
            let submit = if action == Char('e') {
                browser.key(action, 5, false, &load);
                assert!(browser.typing());
                browser.key(Char('9'), 5, false, &load);
                Enter
            } else {
                action
            };
            let submitted = Cell::new(false);
            browser.handle_key(
                KeyEvent::from(submit),
                &Paging::default(),
                &load,
                |target, draft, _| {
                    submitted.set(true);
                    assert_eq!(draft, expected);
                    assert_eq!(target.original, if action == Char('x') { "-5" } else { "" });
                    match &target.kind {
                        EditKind::LocalDeclaration {
                            field,
                            member: saved,
                        } if local => {
                            assert_eq!(
                                (*field, saved),
                                (
                                    DeclarationField::type_setting(kind, setting),
                                    &MemberDefinition::Type(configured)
                                )
                            );
                            assert_eq!((&*target.entry, &*target.field), ("entry", "limit"));
                        }
                        EditKind::Declaration { field, .. } if !local => {
                            assert_eq!(*field, DeclarationField::type_setting(kind, setting));
                            assert_eq!(
                                (&*target.entry, &*target.field),
                                ("tag-definitions", "review.limit")
                            );
                        }
                        _ => unreachable!("unexpected setting writer"),
                    }
                    saved_kind.set(
                        configured
                            .with_setting(setting, draft)
                            .map_err(io::Error::other)?,
                    );
                    let (sender, pending) = mpsc::channel();
                    sender.send(Ok(None)).expect("live receiver");
                    Ok(pending)
                },
            );
            assert!(submitted.get());
            assert!(browser.poll_save(&load));
            let screen = snapshot(&browser, 110, 50).0.join("\n");
            let arm = if setting == min { "├─" } else { "└─" };
            let selected = format!("> {arm}⚬ {}: {}", setting.name, expected);
            assert!(screen.contains(&selected), "{screen}");
        }
    }
    Ok(())
}

#[test]
fn provider_owned_integer_bound_rows_are_visible_and_read_only() {
    let load = |_: &str| {
        let mut doc = document(false)?;
        doc.property_definitions.insert(
            "format.rank".into(),
            MemberDefinition::Type(ValueType::Integer).property_definition(),
        );
        doc.declarations.insert((1, 2), "format.rank".into());
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    for key in [Down, Char('p')] {
        browser.key(key, 5, false, &load);
    }
    browser.select_inspector_path(&["format.rank"], &load);
    browser.key(Char('p'), 5, false, &load);
    browser.select_inspector_path(&["system.property.type"], &load);
    browser.key(Right, 5, false, &load);
    browser.select_inspector_path(&["system.property.type", "min"], &load);
    browser.key(Char('e'), 5, false, &load);
    assert!(!browser.typing());
    let saved = Cell::new(false);
    browser.handle_key(
        KeyEvent::from(Char('x')),
        &Paging::default(),
        &load,
        |_, _, _| {
            saved.set(true);
            Err(io::Error::other("no writable bound"))
        },
    );
    assert!(!saved.get());
}

#[test]
fn edit_inheritance_and_constraints_on_project_and_node_properties() {
    use ardent_core::view::FieldValue;
    use std::sync::atomic::{AtomicUsize, Ordering};

    for local in [false, true] {
        let lookups = Arc::new(AtomicUsize::new(0));
        let key = if local {
            "self:entry.owner"
        } else {
            "review.owner"
        };
        let load = |_: &str| {
            let mut doc = document(false)?;
            let lookups = lookups.clone();
            doc.reference_choices = crate::ReferenceChoices::new(move |_| {
                lookups.fetch_add(1, Ordering::Relaxed);
                Ok(vec![
                    FieldValue::Text("@[notes.md]".into()),
                    FieldValue::Text("@[other.md]".into()),
                ])
            });
            let member = MemberDefinition::draft(
                ValueType::Reference,
                Some(vec![ardent_core::tags::DeclarationValue::Text(
                    "@[notes.md]".into(),
                )]),
            );
            if local {
                doc.tag_entries.insert(1, "entry".into());
                doc.local_members.insert(
                    "entry".into(),
                    (1, [("owner".into(), member.clone())].into_iter().collect()),
                );
            } else {
                doc.tag_definitions
                    .add_property("review", "owner", member.clone())
                    .map_err(io::Error::other)?;
            }
            doc.property_definitions
                .insert(key.into(), member.property_definition());
            doc.declarations.insert((1, 2), key.into());
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
        press(&mut browser, Down);
        press(&mut browser, Char('p'));
        browser.select_inspector_path(&[key], &load);
        press(&mut browser, Char('p'));
        browser.select_inspector_path(&["system.property.allowed-values"], &load);
        press(&mut browser, Char('e'));
        assert!(!browser.typing());
        press(&mut browser, Char('l'));
        browser.select_inspector_path(&["system.property.allowed-values", "@item/0"], &load);
        assert_eq!(lookups.load(Ordering::Relaxed), 0);
        press(&mut browser, Char('e'));
        assert!(browser.typing());
        assert_eq!(lookups.load(Ordering::Relaxed), 1);
        browser.refresh(files(None), &load);
        assert!(
            browser.typing(),
            "refresh must preserve the open list draft"
        );
        press(&mut browser, Down);
        let submitted = Cell::new(false);
        browser.handle_key(
            KeyEvent::from(Enter),
            &Paging::default(),
            &load,
            |target, _, _| {
                let EditKind::FixedChoices {
                    changes: Some(changes),
                    ..
                } = &target.kind
                else {
                    return Err(io::Error::other("expected a direct item edit"));
                };
                assert_eq!(target.row_name, key);
                assert_eq!(changes.baseline, [FieldValue::Text("@[notes.md]".into())]);
                assert_eq!(
                    changes.items,
                    [(Some(0), FieldValue::Text("@[other.md]".into()))]
                );
                submitted.set(true);
                Err(io::Error::other("keep the draft open"))
            },
        );
        assert!(submitted.get());
        press(&mut browser, Esc);
        for (row, field, inputs, expected) in [
            (
                "system.property.formula",
                DeclarationField::PropertyFormula,
                vec![KeyCode::End, Char(' ')],
                "replace(this) ",
            ),
            (
                "target-tag",
                DeclarationField::type_setting(ValueType::Reference, ReferenceType::TARGET_TAG),
                "review".chars().map(Char).collect(),
                "review",
            ),
        ] {
            if field.is_reference_target() {
                browser.select_inspector_path(&["system.property.type"], &load);
                press(&mut browser, Right);
                browser.select_inspector_path(&["system.property.type", row], &load);
            } else {
                browser.select_inspector_path(&[row], &load);
            }
            press(&mut browser, Char('e'));
            assert!(browser.typing());
            for input in inputs {
                press(&mut browser, input);
            }
            browser.handle_key(KeyEvent::from(Enter), &Paging::default(), &load, |target, text, _| {
                assert_eq!(text, expected);
                if local {
                    assert!(matches!(target.kind, EditKind::LocalDeclaration {field: actual, ..} if actual == field));
                    assert_eq!((&*target.entry, &*target.field, &*target.row_name), ("entry", "owner", key));
                } else {
                    assert!(matches!(target.kind.writer(), EditKind::Declaration {field: actual, ..} if *actual == field));
                    assert_eq!(target.field, key);
                }
                Err(io::Error::other("keep the draft open"))
            });
            press(&mut browser, Esc);
        }
    }
}

#[test]
fn append_edit_and_remove_fixed_choices_directly_in_the_property_tree() {
    use std::cell::RefCell;

    use ardent_core::tags::DeclarationValue;
    use ardent_core::view::FieldValue;

    let saved = RefCell::new(vec!["first".to_owned(), "x,y".to_owned()]);
    let load = |_: &str| {
        let mut doc = document(false)?;
        doc.property_uses = crate::PropertyUses::new(|_| {
            Ok(ardent_core::properties::ChoiceUses {
                values: vec![FieldValue::Text("first".into()); 2],
                ..Default::default()
            })
        });
        let choices = saved
            .borrow()
            .iter()
            .cloned()
            .map(DeclarationValue::Text)
            .collect();
        let member = MemberDefinition::draft(ValueType::String, Some(choices));
        doc.tag_definitions
            .add_property("review", "state", member.clone())
            .map_err(io::Error::other)?;
        doc.declarations.insert((1, 2), "review.state".into());
        doc.property_definitions
            .insert("review.state".into(), member.property_definition());
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    press(&mut browser, Down);
    press(&mut browser, Char('p'));
    browser.select_inspector_path(&["review.state"], &load);
    press(&mut browser, Char('p'));
    browser.select_inspector_path(&["system.property.allowed-values"], &load);
    press(&mut browser, Char('e'));
    assert!(!browser.typing());
    press(&mut browser, Char('a'));
    press(&mut browser, Char('z'));
    press(&mut browser, Esc);
    assert_eq!(*saved.borrow(), ["first", "x,y"]);

    let submit = |browser: &mut Browser, key, expected: &[&str]| {
        browser.handle_key(
            KeyEvent::from(key),
            &Paging::default(),
            &load,
            |target, _, _| {
                let EditKind::FixedChoices {
                    changes: Some(changes),
                    ..
                } = &target.kind
                else {
                    return Err(io::Error::other("expected a fixed-choice edit"));
                };
                let next: Vec<_> = changes
                    .items
                    .iter()
                    .map(|(_, item)| {
                        let FieldValue::Text(text) = item else {
                            unreachable!("string item")
                        };
                        text.clone()
                    })
                    .collect();
                assert_eq!(next, expected);
                *saved.borrow_mut() = next;
                let (sender, pending) = mpsc::channel();
                sender.send(Ok(None)).expect("live receiver");
                Ok(pending)
            },
        );
        assert!(browser.poll_save(&load));
        assert_eq!(*saved.borrow(), expected);
    };
    browser.select_inspector_path(&["system.property.allowed-values"], &load);
    press(&mut browser, Char('a'));
    press(&mut browser, Char('z'));
    submit(&mut browser, Enter, &["first", "x,y", "z"]);
    browser.select_inspector_path(&["system.property.allowed-values", "@item/1"], &load);
    press(&mut browser, Char('e'));
    press(&mut browser, Char('!'));
    submit(&mut browser, Enter, &["first", "x,y!", "z"]);
    browser.select_inspector_path(&["system.property.allowed-values", "@item/0"], &load);
    for cancel in [true, false] {
        press(&mut browser, Char('d'));
        assert!(
            snapshot(&browser, 110, 30)
                .0
                .join("\n")
                .contains("Choose a replacement")
        );
        press(&mut browser, Enter);
        let screen = snapshot(&browser, 110, 30).0.join("\n");
        assert!(screen.contains("Confirm replacement"), "{screen}");
        assert!(
            screen.contains(r#"Replace "first" with "x,y!" in 2 saved uses?"#),
            "{screen}"
        );
        if cancel {
            press(&mut browser, Esc);
            assert_eq!(*saved.borrow(), ["first", "x,y!", "z"]);
        }
    }
    submit(&mut browser, Enter, &["x,y!", "z"]);
}

#[test]
fn rename_a_project_or_local_declaration_from_its_name_row() {
    for local in [false, true] {
        let owner = if local { "self:entry" } else { "review" };
        let original_key = format!("{owner}.state");
        let saved = Cell::new(false);
        let load = |_: &str| {
            let mut doc = document(false)?;
            let name = if saved.get() { "status" } else { "state" };
            let key = format!("{owner}.{name}");
            let member = MemberDefinition::Type(ValueType::String);
            if local {
                doc.tag_entries.insert(1, "entry".into());
                doc.local_members.insert(
                    "entry".into(),
                    (1, [(name.into(), member.clone())].into_iter().collect()),
                );
            } else {
                doc.tag_definitions
                    .add_property(owner, name, member.clone())
                    .map_err(io::Error::other)?;
            }
            Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("properties")[2]
                .name = name.into();
            doc.property_definitions
                .insert(key.clone(), member.property_definition());
            doc.declarations.insert((1, 2), key);
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
        press(&mut browser, Down);
        press(&mut browser, Char('p'));
        browser.select_inspector_path(&[&original_key], &load);
        press(&mut browser, Char('p'));
        if local {
            let screen = snapshot(&browser, 110, 50).0.join("\n");
            assert!(
                screen.contains("self.state") && !screen.contains("self:"),
                "{screen}"
            );
        }
        browser.select_inspector_path(&["system.root.name"], &load);
        press(&mut browser, Char('e'));
        assert!(browser.typing());
        for key in [Backspace, Char('u'), Char('s')] {
            press(&mut browser, key);
        }
        browser.handle_key(
            KeyEvent::from(Enter),
            &Paging::default(),
            &load,
            |target, text, _| {
                assert_eq!(text, "status");
                assert_eq!(
                    target.kind,
                    EditKind::RenameProperty {
                        member: MemberDefinition::Type(ValueType::String)
                    }
                );
                assert_eq!(target.row_name, original_key);
                assert_eq!(target.original, "state");
                if local {
                    assert_eq!(
                        (&*target.entry, &*target.field, &*target.plugin),
                        ("entry", "state", TAG_VIEW)
                    );
                } else {
                    assert_eq!(
                        (&*target.entry, &*target.field, &*target.plugin),
                        ("tag-definitions", "review.state", "")
                    );
                }
                saved.set(true);
                let (sender, pending) = mpsc::channel();
                sender.send(Err(unflushed_edit())).expect("live receiver");
                Ok(pending)
            },
        );
        retry_directory_sync(&mut browser, &load);
        assert!(saved.get());
        let screen = snapshot(&browser, 100, 40).0.join("\n");
        assert!(screen.contains("> ⚬ name: status"), "{screen}");
    }
}

#[test]
fn the_builtin_property_name_has_no_rename_writer() {
    let load = |_: &str| document(false);
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    browser.key(Down, 5, false, &load);
    browser.key(Char('p'), 5, false, &load);
    browser.select_inspector_path(&["system.root.base"], &load);
    browser.key(Char('p'), 5, false, &load);
    browser.select_inspector_path(&["system.root.name"], &load);
    browser.key(Char('e'), 5, false, &load);
    assert!(!browser.typing());
}

#[test]
fn editing_the_formula_saves_without_an_unlink_confirmation() {
    let load = |_: &str| document(false);
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    browser.key(Down, 5, false, &load);
    browser.key(Char('p'), 5, false, &load);
    browser.select_inspector_path(&["review.priority"], &load);
    browser.key(Char('p'), 5, false, &load);
    browser.select_inspector_path(&["system.property.formula"], &load);
    browser.key(Char('e'), 5, false, &load);
    browser.key(KeyCode::End, 5, false, &load);
    browser.key(Char(' '), 5, false, &load);
    let (_sender, pending) = mpsc::channel();
    browser.handle_key(
        KeyEvent::from(Enter),
        &Paging::default(),
        &load,
        |_, text, _| {
            assert_eq!(text, "replace(this) ");
            Ok(pending)
        },
    );
    assert!(snapshot(&browser, 110, 40).0.join("\n").contains("Saving"));
}

#[test]
fn delete_the_node_local_list_header_inline_after_confirmation() {
    let deleted = Cell::new(false);
    let load = |_: &str| {
        let mut doc = document(false)?;
        doc.tag_entries.insert(1, "entry".into());
        if !deleted.get() {
            let member = MemberDefinition::Type(ValueType::StringList);
            let name = "words";
            let key = "self:entry.words";
            doc.local_members.insert(
                "entry".into(),
                (1, [(name.into(), member.clone())].into_iter().collect()),
            );
            doc.property_definitions
                .insert(key.into(), member.property_definition());
            let rows = Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("fixture node");
            doc.declarations.insert((1, rows.len()), key.into());
            rows.push(Property {
                name: name.into(),
                value: r#"["a","a"]"#.into(),
                inline: true,
            });
        }
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, KeyCode::Tab] {
        press(&mut browser, key);
    }
    // The tags, type and priority rows in this fixture are hidden inline.
    press(&mut browser, Char('d'));
    let rows = snapshot(&browser, 110, 30).0;
    let title = rows
        .iter()
        .position(|row| row.contains("Confirm deletion"))
        .expect("confirmation dialog");
    assert!(title > 0 && title < 15);
    assert!(rows[title + 1].contains("│ Delete property words and its saved values?"));
    assert!(rows[title + 3].contains("│ Enter confirm · Esc cancel"));
    let (_, first) = snapshot(&browser, 16, 4);
    assert!(first.more);
    browser.handle_key(Enter.into(), &first, &load, |_, _, _| {
        unreachable!("cannot confirm before the last page")
    });
    browser.key(KeyCode::PageDown, first.page_height, first.more, &load);
    let (_, next) = snapshot(&browser, 16, 4);
    assert!(next.first_row > first.first_row);
    assert!(
        !rows
            .last()
            .expect("message bar")
            .contains("Delete property")
    );
    press(&mut browser, Esc);
    assert!(!browser.typing());
    press(&mut browser, Char('p'));
    press(&mut browser, Char('d'));
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("Delete property words")
    );
    press(&mut browser, Esc);
    press(&mut browser, Esc);
    press(&mut browser, Char('d'));
    browser.handle_key(Enter.into(), &Paging::default(), &load, |_, _, _| {
        Err(io::Error::other("Deletion failed"))
    });
    let rows = snapshot(&browser, 110, 30).0;
    assert!(
        rows.last()
            .expect("message bar")
            .contains("Deletion failed")
    );
    assert_eq!(rows.join("\n").matches("Deletion failed").count(), 1);
    browser.handle_key(Enter.into(), &Paging::default(), &load, |target, _, _| {
        assert_eq!(
            target.kind,
            EditKind::DeleteProperty {
                member: MemberDefinition::Type(ValueType::StringList)
            }
        );
        assert_eq!(
            (
                &*target.entry,
                &*target.field,
                &*target.row_name,
                &*target.original
            ),
            ("entry", "words", "self:entry.words", "words")
        );
        deleted.set(true);
        let (sender, pending) = mpsc::channel();
        sender.send(Err(unflushed_edit())).expect("live receiver");
        Ok(pending)
    });
    retry_directory_sync(&mut browser, &load);
    assert!(deleted.get());
    assert!(
        !snapshot(&browser, 100, 30)
            .0
            .join("\n")
            .contains("no longer available")
    );
}

#[test]
fn only_the_declaring_tag_can_delete_its_property() {
    let load = |_: &str| {
        let mut doc = document(true)?;
        doc.tag_definitions = Config::from_yaml(
            "schema: 1\ntag-definitions: {review: {properties: {priority: list<integer>}}, urgent: {tags: [review]}}"
        ).map_err(io::Error::other)?.tag_definitions;
        let member = MemberDefinition::Type(ValueType::IntegerList);
        let key = "review.priority";
        let mut copied = editing_document("[7,7]")?
            .edits
            .remove(&(1, 2))
            .expect("fixture target");
        copied.field = key.into();
        copied.row_name = key.into();
        copied.plugin = TAG_VIEW.into();
        copied.kind = EditKind::Tag {
            declaration: ValueType::IntegerList,
            original: ardent_core::view::FieldValue::Values(
                vec![ardent_core::view::FieldValue::Integer(7); 2],
            ),
        };
        doc.edits.insert((1, 2), copied);
        doc.property_definitions
            .insert(key.into(), member.property_definition());
        Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("fixture row")[2]
            .value = "[7,7]".into();
        doc.tags.insert(1, vec!["urgent".into()]);
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, Char('p')] {
        press(&mut browser, key);
    }
    for key in ["system.root.base", "review.priority"] {
        browser.select_inspector_path(&[key], &load);
        press(&mut browser, Char('d'));
        assert!(!browser.typing());
    }
    browser.select_inspector_path(&["review.priority"], &load);
    press(&mut browser, Right);
    browser.select_inspector_path(&["review.priority", "@item/0"], &load);
    let removed = Cell::new(false);
    browser.handle_key(
        Char('d').into(),
        &Paging::default(),
        &load,
        |target, text, _| {
            assert!(matches!(target.kind, EditKind::Tag { .. }));
            assert_eq!(text, "[7]");
            removed.set(true);
            let (sender, pending) = mpsc::channel();
            sender.send(Ok(None)).expect("live receiver");
            Ok(pending)
        },
    );
    assert!(browser.poll_save(&load));
    assert!(removed.get());
    browser.select_inspector_path(&["system.root.tags"], &load);
    press(&mut browser, Right);
    browser.select_inspector_path(&["system.root.tags", "urgent"], &load);
    press(&mut browser, Char('t'));
    browser.select_inspector_path(&["review.priority"], &load);
    press(&mut browser, Char('d'));
    assert!(!browser.typing());
    press(&mut browser, Char('p'));
    press(&mut browser, Char('d'));
    assert!(
        !browser.typing(),
        "an inherited declaration remains owned by its tag"
    );
    press(&mut browser, Esc);
    browser.select_inspector_path(&["system.root.tags"], &load);
    press(&mut browser, Right);
    browser.select_inspector_path(&["system.root.tags", "review"], &load);
    press(&mut browser, Char('t'));
    browser.select_inspector_path(&["review.priority"], &load);
    press(&mut browser, Char('d'));
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("Delete property review.priority")
    );
    press(&mut browser, Esc);
    press(&mut browser, Char('p'));
    press(&mut browser, Char('d'));
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("Delete property review.priority")
    );
    let submitted = Cell::new(false);
    browser.handle_key(Enter.into(), &Paging::default(), &load, |target, _, _| {
        assert_eq!(
            target.kind,
            EditKind::DeleteProperty {
                member: MemberDefinition::Type(ValueType::IntegerList)
            }
        );
        assert_eq!(
            (&*target.entry, &*target.field, &*target.original),
            ("tag-definitions", "review.priority", "priority")
        );
        submitted.set(true);
        Err(io::Error::other("test writer"))
    });
    assert!(submitted.get());
}

#[test]
fn edit_local_value_without_recursing_and_restore_either_input() {
    use ardent_core::view::FieldValue;
    let load = |_: &str| {
        let mut doc = document(true)?;
        doc.tag_definitions
            .set_declaration_field(
                "tag-definitions",
                "review.priority",
                DeclarationField::PropertyFormula,
                "this.value * 2",
            )
            .map_err(io::Error::other)?;
        let local = FieldValue::Integer(4);
        doc.local_values.insert((1, 2), Some(local.clone()));
        doc.edits.insert(
            (1, 2),
            EditTarget {
                kind: EditKind::Tag {
                    declaration: ValueType::Integer,
                    original: local,
                },
                file: "notes.md".into(),
                node: doc.outline.nodes[1].path.clone(),
                plugin: TAG_VIEW.into(),
                entry: "entry".into(),
                field: "review.priority".into(),
                row_name: "review.priority".into(),
                original: "4".into(),
            },
        );
        Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("fixture")[2]
            .value = "8".into();
        Ok(doc)
    };
    for key in ["system.property.value", "system.property.formula"] {
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, KeyCode::Tab, Char('p')] {
            browser.key(key, 5, false, &load);
        }
        browser.select_inspector_path(&[key], &load);
        let screen = snapshot(&browser, 120, 45).0.join("\n");
        assert!(
            screen.contains("value: 4") && screen.contains("this.value * 2"),
            "{screen}"
        );
        if key.ends_with("value") {
            browser.key(Char('p'), 5, false, &load);
            browser.key(Char('e'), 5, false, &load);
            assert!(browser.typing());
            browser.key(Esc, 5, false, &load);
        }
        let sent = Cell::new(false);
        browser.handle_key(
            KeyEvent::from(Char('r')),
            &Paging::default(),
            &load,
            |target, text, _| {
                assert!(target.kind.restoring());
                assert_eq!(target.field, "review.priority");
                assert_eq!(
                    matches!(target.kind.writer(), EditKind::Tag { .. }),
                    key.ends_with("value")
                );
                assert!(text.is_empty());
                sent.set(true);
                let (reply, pending) = mpsc::channel();
                reply
                    .send(Err(SaveError::Rejected(io::Error::other(
                        "a value is required",
                    ))))
                    .expect("reply");
                Ok(pending)
            },
        );
        assert!(sent.get(), "{key}");
        assert!(browser.poll_save(&load));
        assert!(!browser.typing());
        let screen = snapshot(&browser, 120, 45).0.join("\n");
        assert!(
            screen.contains("value: 4") && screen.contains("this.value * 2"),
            "{screen}"
        );
    }
}

#[test]
fn optional_application_does_not_require_its_owners_properties() -> io::Result<()> {
    let mut doc = document(true)?;
    doc.tag_definitions = Config::from_yaml(
        "schema: 1\ntag-definitions:\n  review: {properties: {priority: integer}, requires: [review.priority]}\n  optional: {tags: [{tag: review, required: false}]}\n"
    ).map_err(io::Error::other)?.tag_definitions;
    doc.tags.insert(1, vec!["optional".into()]);
    assert!(!doc.property_definition(1, 2).expect("priority").1.required);
    doc.tags.insert(1, vec!["review".into()]);
    assert!(doc.property_definition(1, 2).expect("priority").1.required);
    Ok(())
}

#[test]
fn required_marks_follow_the_receiver_and_only_local_requirements_are_editable() -> io::Result<()> {
    for active in [true, false] {
        let load = |_: &str| {
            let mut doc = document(true)?;
            if active {
                doc.tag_definitions
                    .set_declaration_field(
                        "tag-definitions",
                        "review",
                        DeclarationField::TagRequires,
                        "review.priority",
                    )
                    .map_err(io::Error::other)?;
            }
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        let press = |b: &mut Browser, key: KeyCode| b.key(key, 5, false, &load);
        press(&mut browser, Down);
        let check = |browser: &Browser| {
            let view = snapshot(browser, 120, 42).0.join("\n");
            let label = if active {
                "priority*: 7"
            } else {
                "priority: 7"
            };
            assert!(view.contains(label), "{view}");
        };
        press(&mut browser, KeyCode::Tab);
        check(&browser);
        press(&mut browser, KeyCode::Tab);
        press(&mut browser, Char('p'));
        check(&browser);
        for key in [Down, Right, Down, Char('t')] {
            press(&mut browser, key);
        }
        browser.select_inspector_path(&["system.tag.requires"], &load);
        let view = snapshot(&browser, 120, 42).0.join("\n");
        if active {
            assert!(view.contains("review.priority (#review)"), "{view}");
        }
        press(&mut browser, Char('e'));
        assert!(browser.typing(), "{view}");
    }
    Ok(())
}

#[test]
fn edit_local_rules_without_exposing_inherited_rules_to_the_writer() -> io::Result<()> {
    let load = |_: &str| {
        let mut doc = document(true)?;
        doc.tag_definitions = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  reviewer:
    invariants:
      - {name: inherited, formula: 'true', message: From parent}
  review:
    base: reviewer
    properties: {priority: integer}
    invariants:
      - {name: valid, formula: 'true', message: From review}
"#,
        )
        .map_err(io::Error::other)?
        .tag_definitions;
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |b: &mut Browser, key| b.key(key, 5, false, &load);
    for key in [Down, Char('p'), Down, Right, Down, Char('t')] {
        press(&mut browser, key);
    }
    browser.select_inspector_path(&["local rules"], &load);
    press(&mut browser, Char('a'));
    assert!(
        browser.typing(),
        "{}",
        snapshot(&browser, 120, 42).0.join("\n")
    );
    press(&mut browser, Esc);
    assert!(!browser.typing());
    browser.select_inspector_path(&["local rules"], &load);
    press(&mut browser, Right);
    browser.select_inspector_path(&["local rules", "@item/0"], &load);
    press(&mut browser, Char('e'));
    assert!(browser.typing());
    let screen = snapshot(&browser, 150, 55).0.join("\n");
    assert!(
        screen.contains("From review") && !screen.contains("From parent"),
        "{screen}"
    );
    press(&mut browser, Esc);
    browser.select_inspector_path(&["system.tag.invariants"], &load);
    press(&mut browser, Right);
    browser.select_inspector_path(&["system.tag.invariants", "#reviewer.inherited"], &load);
    press(&mut browser, Char('e'));
    assert!(!browser.typing());
    press(&mut browser, Right);
    let screen = snapshot(&browser, 150, 55).0.join("\n");
    assert!(
        screen.contains("#system.rule") && screen.contains("From parent"),
        "{screen}"
    );
    browser.select_inspector_path(
        &["system.tag.invariants", "#reviewer.inherited", "owner"],
        &load,
    );
    press(&mut browser, Char('t'));
    let screen = snapshot(&browser, 150, 55).0.join("\n");
    assert!(screen.contains("#reviewer properties"), "{screen}");
    press(&mut browser, Esc);
    assert!(
        snapshot(&browser, 150, 55)
            .0
            .join("\n")
            .contains("From parent")
    );
    Ok(())
}
