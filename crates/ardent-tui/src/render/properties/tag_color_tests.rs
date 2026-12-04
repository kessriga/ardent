use std::cell::Cell;
use std::io;
use std::sync::Arc;

use ardent_core::config::Config;
use ardent_core::properties::Property;
use ardent_core::theme::Rgb;
use crossterm::event::KeyCode::{Char, Down, Right, Up};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, style::Color};

use crate::tests::{files, scanned_document};
use crate::{Browser, Document, Screen};

const RED: Color = Color::Rgb(255, 0, 0);
const BLUE: Color = Color::Rgb(0, 0, 255);
const GREEN: Color = Color::Rgb(0, 255, 0);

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
    doc.tags.insert(
        0,
        vec![
            ("urgent".into(), Rgb(255, 0, 0)),
            ("review".into(), review),
            ("issue".into(), Rgb(0, 255, 0)),
        ],
    );
    for (node, key, value) in [
        (0, "root.type", "root"),
        (0, "root.tags", "#urgent #review #issue"),
        (0, "root.description", "#review"),
        (0, "issue.priority", "7"),
        (1, "root.type", "root"),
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
    assert_eq!(value_colors(&folded, "tags: ", "#urgent"), vec![RED; 7]);
    assert_eq!(value_colors(&folded, "#urgent ", "#review"), vec![BLUE; 7]);
    assert!(!value_colors(&folded, "description: ", "#review").contains(&BLUE));

    for key in [Down, Right, Down, Down, Right, Down, Right, Down] {
        press(&mut browser, key);
    }
    let expanded = modal(&browser, 100)?;
    for (prefix, value, color) in [
        ("tag: ", "urgent", RED),
        ("tag: ", "review", BLUE),
        ("children: ", "review", Color::DarkGray),
        ("▸ ", "review", Color::DarkGray),
    ] {
        assert_eq!(
            value_colors(&expanded, prefix, value),
            vec![color; value.len()]
        );
    }
    press(&mut browser, Up);
    press(&mut browser, Up);
    press(&mut browser, Char('t'));
    let definition = modal(&browser, 100)?;
    assert_eq!(value_colors(&definition, "┌─", "#review"), vec![BLUE; 7]);
    assert_eq!(value_colors(&definition, "tags: ", "#urgent"), vec![RED; 7]);
    assert_eq!(
        value_colors(&definition, "children: ", "review"),
        vec![Color::DarkGray; 6]
    );
    Ok(())
}

#[test]
fn property_title_colors_the_marker_and_owner() -> io::Result<()> {
    let load = |_: &str| Ok(document(Rgb(0, 0, 255)));
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    for key in [Char('p'), Down, Down, Down, Down] {
        browser.key(key, 5, false, &load);
    }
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
                .contains("description:")
        })
    };
    let before = description_row(&modal(&browser, 24)?).expect("description below tags");
    press(&mut browser, Down);
    assert_eq!(description_row(&modal(&browser, 24)?), Some(before));

    for (rgb, color) in [(Rgb(0, 0, 255), BLUE), (Rgb(0, 255, 0), GREEN)] {
        review.set(rgb);
        browser.refresh(files(None), &load);
        let selected = modal(&browser, 50)?;
        assert_eq!(value_colors(&selected, "tags: ", "#urgent"), vec![RED; 7]);
        assert_eq!(
            value_colors(&selected, "#urgent ", "#review"),
            vec![color; 7]
        );
    }
    press(&mut browser, Right);
    let expanded = modal(&browser, 24)?;
    assert_eq!(value_colors(&expanded, "tag: ", "urgent"), vec![RED; 6]);
    assert_eq!(value_colors(&expanded, "tag: ", "review"), vec![GREEN; 6]);
    Ok(())
}
