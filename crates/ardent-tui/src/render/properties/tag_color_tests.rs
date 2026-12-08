use std::cell::Cell;
use std::io;
use std::sync::Arc;

use ardent_core::config::Config;
use ardent_core::properties::Property;
use ardent_core::theme::Rgb;
use crossterm::event::KeyCode::{BackTab, Char, Right, Tab};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, style::Color};

use crate::tests::{files, scanned_document};
use crate::{Browser, Document, Screen};

const RED: Color = Color::Rgb(255, 0, 0);
const BLUE: Color = Color::Rgb(0, 0, 255);
const GREEN: Color = Color::Rgb(0, 255, 0);

#[test]
fn copied_color_properties_preview_their_local_value() -> io::Result<()> {
    use ardent_core::tags::PropertyDefinition;

    let key = "@self:entry.color";
    let load = |_: &str| {
        let mut doc = document(Rgb(0, 0, 255));
        let properties = Arc::make_mut(&mut doc.properties).entry(0).or_default();
        doc.declarations.insert((0, properties.len()), key.into());
        properties.push(Property {
            name: "color".into(),
            value: "#00ff00".into(),
            inline: false,
        });
        doc.property_definitions
            .insert(key.into(), PropertyDefinition::new("Color", false));
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    browser.key(Char('p'), 5, false, &load);
    browser.select_inspector_path(&[key], &load);
    assert_eq!(
        value_colors(&modal(&browser, 100)?, "Preview ", "■ #00ff00"),
        vec![GREEN; 9]
    );
    Ok(())
}

fn document(review: Rgb) -> Document {
    let mut doc = scanned_document("markdown", "notes.md", String::new(), &[]);
    doc.tag_definitions = Config::from_yaml(&format!(
        "schema: 1\ntag-definitions:\n  urgent: {{color: '#ff0000'}}\n  review: {{tags: [urgent], color: '{review}', children: [review]}}\n  issue: {{color: '#00ff00', properties: {{priority: integer}}}}"
    ))
    .expect("valid tag definitions")
    .tag_definitions;
    let file = doc.outline.nodes[0].path.clone();
    doc.outline
        .add_required_children(|node| {
            if node.path == file {
                vec!["review"]
            } else {
                vec![]
            }
        })
        .expect("direct child");
    doc.tags
        .insert(0, vec!["urgent".into(), "review".into(), "issue".into()]);
    for (node, key, value) in [
        (0, "system.root.type", "system.root"),
        (0, "system.root.tags", "#urgent #review #issue"),
        (0, "system.root.description", "#review"),
        (0, "issue.priority", "7"),
        (1, "system.root.type", "system.root"),
    ] {
        let properties = Arc::make_mut(&mut doc.properties).entry(node).or_default();
        doc.declarations
            .insert((node, properties.len()), key.into());
        properties.push(Property {
            name: key.rsplit_once('.').expect("qualified property").1.into(),
            value: value.into(),
            inline: false,
        });
    }
    doc
}

fn modal(browser: &Browser, width: u16) -> io::Result<Buffer> {
    let Some(Screen::Outline(page)) = browser.screen() else {
        return Err(io::Error::other("expected an outline"));
    };
    let cursor = browser.property_cursor().expect("open properties");
    let mut terminal = Terminal::new(TestBackend::new(width, 50)).expect("test terminal");
    terminal
        .draw(|frame| {
            super::draw(frame, frame.area(), page, cursor, browser);
        })
        .expect("draw frame");
    Ok(terminal.backend().buffer().clone())
}

fn value_colors(buffer: &Buffer, prefix: &str, value: &str) -> Vec<Color> {
    let needle = format!("{prefix}{value}");
    (0..buffer.area.height)
        .find_map(|y| {
            let row: String = (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect();
            let start = row.find(&needle)?;
            let x = row[..start + prefix.len()].chars().count() as u16;
            Some(
                (x..x + value.chars().count() as u16)
                    .map(|x| buffer[(x, y)].fg)
                    .collect(),
            )
        })
        .expect("property value present in rendered modal")
}

#[test]
fn only_tag_references_use_tag_colors_in_values_and_definitions() -> io::Result<()> {
    let load = |_: &str| Ok(document(Rgb(0, 0, 255)));
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |browser: &mut Browser, key| browser.key(key, 5, false, &load);
    press(&mut browser, Char('p'));
    let folded = modal(&browser, 100)?;
    assert_eq!(value_colors(&folded, "tags: [", "#urgent"), vec![RED; 7]);
    assert_eq!(value_colors(&folded, "#urgent, ", "#review"), vec![BLUE; 7]);
    assert!(!value_colors(&folded, "description: ", "#review").contains(&BLUE));

    browser.select_inspector_path(&["system.root.tags"], &load);
    press(&mut browser, Right);
    browser.select_inspector_path(&["system.root.tags", "review"], &load);
    press(&mut browser, Right);
    browser.select_inspector_path(
        &["system.root.tags", "review", "system.tag.children"],
        &load,
    );
    press(&mut browser, Right);
    let expanded = modal(&browser, 100)?;
    for (prefix, value, color) in [
        ("▸ ", "#urgent", RED),
        ("▾ ", "#review", BLUE),
        ("children: [", "review", Color::DarkGray),
        ("▸ ", "review", Color::DarkGray),
    ] {
        assert_eq!(
            value_colors(&expanded, prefix, value),
            vec![color; value.len()]
        );
    }
    browser.select_inspector_path(&["system.root.tags", "review"], &load);
    press(&mut browser, Char('t'));
    let definition = modal(&browser, 100)?;
    assert_eq!(value_colors(&definition, "┌─", "#review"), vec![BLUE; 7]);
    assert_eq!(
        value_colors(&definition, "tags: [", "#urgent"),
        vec![RED; 7]
    );
    assert_eq!(
        value_colors(&definition, "children: [", "review"),
        vec![Color::DarkGray; 6]
    );
    Ok(())
}

#[test]
fn property_title_colors_the_marker_and_owner() -> io::Result<()> {
    let load = |_: &str| Ok(document(Rgb(0, 0, 255)));
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    browser.key(Char('p'), 5, false, &load);
    browser.select_inspector_path(&["issue.priority"], &load);
    let body = modal(&browser, 100)?;
    let lines: Vec<String> = (0..body.area.height)
        .map(|y| {
            (0..body.area.width)
                .map(|x| body[(x, y)].symbol())
                .collect()
        })
        .collect();
    let issue = lines
        .iter()
        .position(|line| line.contains("┄ #issue ┄"))
        .expect("issue divider");
    assert!(lines[issue].contains("┄ │"), "{}", lines[issue]);
    assert!(lines[issue + 1].contains("│> ⚬ priority: 7"), "{lines:?}");
    assert!(lines.iter().skip(issue + 1).all(|line| !line.contains("┄")));
    browser.key(Char('p'), 5, false, &load);
    let title = modal(&browser, 100)?;
    assert_eq!(value_colors(&title, "┌─", "⁘issue"), vec![GREEN; 6]);
    assert_eq!(
        value_colors(&title, "┌─⁘issue", ".priority properties"),
        vec![Color::Reset; ".priority properties".len()]
    );
    Ok(())
}

#[test]
fn group_keys_keep_the_first_group_visible_and_restore_mixed_groups_together() {
    let load = |_: &str| Ok(document(Rgb(0, 0, 255)));
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |browser: &mut Browser, key| browser.key(key, 5, false, &load);
    let screen = |browser: &Browser| {
        let frame = crate::render::snapshot(browser, 104, 35).0.join("\n");
        assert!(
            frame.contains("type: #system.root") && frame.contains("description: #review"),
            "{frame}"
        );
        frame
    };
    press(&mut browser, Char('p'));
    browser.select_inspector_path(&["@children/review"], &load);
    press(&mut browser, Char('p'));
    let declaration = crate::render::snapshot(&browser, 104, 35).0.join("\n");
    assert!(
        declaration.contains("⁘system.tag.children properties")
            && declaration.contains("value-type: List<Node>"),
        "{declaration}"
    );
    press(&mut browser, crossterm::event::KeyCode::Esc);
    let open = screen(&browser);
    assert!(
        open.contains("┄ #review ┄")
            && open.contains("│> ▸ children: [review]")
            && open.contains("priority: 7"),
        "{open}"
    );
    assert!(!open.contains("┄ #system.tag "), "{open}");
    press(&mut browser, Tab);
    let mixed = screen(&browser);
    assert!(
        mixed.contains("│> ┄ #review... ┄")
            && !mixed.contains("children: [review]")
            && mixed.contains("priority: 7"),
        "{mixed}"
    );
    press(&mut browser, Tab);
    let reopened = screen(&browser);
    assert!(
        reopened.contains("│> ┄ #review ┄") && reopened.contains("children: [review]"),
        "{reopened}"
    );
    press(&mut browser, Tab);
    assert_eq!(screen(&browser), mixed);
    browser.select_inspector_path(&["issue.priority"], &load);
    press(&mut browser, BackTab);
    let folded = screen(&browser);
    for label in ["#urgent", "#review", "#issue"] {
        assert!(folded.contains(&format!("┄ {label}... ┄")), "{folded}");
    }
    assert!(
        !folded.contains("priority: 7")
            && !folded.contains("children: [review]")
            && folded.contains("│> ┄ #issue... ┄"),
        "{folded}"
    );
    press(&mut browser, BackTab);
    let restored = screen(&browser);
    assert!(
        restored.contains("children: [review]") && restored.contains("priority: 7"),
        "{restored}"
    );
    assert!(restored.contains("│> ┄ #issue ┄"), "{restored}");
}

#[test]
fn selecting_a_long_tag_list_keeps_one_row_and_expands_to_every_tag() -> io::Result<()> {
    let review = Cell::new(Rgb(0, 0, 255));
    let load = |_: &str| Ok(document(review.get()));
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let press = |browser: &mut Browser, key| browser.key(key, 5, false, &load);
    press(&mut browser, Char('p'));
    let description_row = |buffer: &Buffer| {
        (0..buffer.area.height).find(|&y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .contains("descrip")
        })
    };
    let before = description_row(&modal(&browser, 24)?).expect("description below tags");
    browser.select_inspector_path(&["system.root.tags"], &load);
    assert_eq!(description_row(&modal(&browser, 24)?), Some(before));

    for (rgb, color) in [(Rgb(0, 0, 255), BLUE), (Rgb(0, 255, 0), GREEN)] {
        review.set(rgb);
        browser.refresh(files(None), &load);
        let selected = modal(&browser, 50)?;
        assert_eq!(value_colors(&selected, "tags: [", "#urgent"), vec![RED; 7]);
        assert_eq!(
            value_colors(&selected, "#urgent, ", "#review"),
            vec![color; 7]
        );
    }
    press(&mut browser, Right);
    let expanded = modal(&browser, 24)?;
    assert_eq!(value_colors(&expanded, "▸ ", "#urgent"), vec![RED; 7]);
    assert_eq!(value_colors(&expanded, "▸ ", "#review"), vec![GREEN; 7]);
    Ok(())
}

#[test]
fn moving_the_cursor_reveals_only_the_selected_rows_reference_addresses() -> io::Result<()> {
    let source = r"See @[list.md#list.1/item.1] and @[other.md#案\/内\]]";
    let load = |_: &str| {
        let mut doc = document(Rgb(0, 0, 255));
        Arc::make_mut(&mut doc.orphaned_references).insert("list.md#list.1/item.1".into());
        let rows = Arc::make_mut(&mut doc.properties)
            .get_mut(&0)
            .expect("file properties");
        rows[2].value = source.into();
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    browser.key(Char('p'), 5, false, &load);
    let pink = super::super::rgb(&super::super::property_style::REFERENCE_COLOR);
    let preview = modal(&browser, 110)?;
    assert_eq!(
        value_colors(&preview, "description: See ", "×item.1"),
        vec![pink; 7]
    );
    assert_eq!(value_colors(&preview, " and ", "案"), vec![pink]);
    assert!(!value_colors(&preview, "description: ", "See ").contains(&pink));
    browser.select_inspector_path(&["system.root.description"], &load);
    assert!(
        !value_colors(
            &modal(&browser, 110)?,
            "description: See ",
            "@[list.md#list.1/item.1]"
        )
        .contains(&pink)
    );
    browser.select_inspector_path(&["system.root.tags"], &load);
    assert_eq!(
        value_colors(&modal(&browser, 110)?, "description: See ", "×item.1"),
        vec![pink; 7]
    );
    Ok(())
}
