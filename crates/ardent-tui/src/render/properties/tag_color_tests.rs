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
        "schema: 1\ntag-definitions:\n  urgent: {{base: [tag], color: '#ff0000'}}\n  review: {{base: [urgent], color: '{review}', children: [review]}}"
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
        vec![("urgent".into(), Rgb(255, 0, 0)), ("review".into(), review)],
    );
    for (node, key, value) in [
        (0, "root.type", "root"),
        (0, "root.tags", "#urgent #review"),
        (0, "root.description", "#review"),
        (1, "root.type", "root"),
    ] {
        let properties = Arc::make_mut(&mut doc.properties).entry(node).or_default();
        doc.declarations
            .insert((node, properties.len()), key.into());
        properties.push(Property {
            name: key.strip_prefix("root.").expect("root property").into(),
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
            super::draw(frame, frame.area(), page, cursor, "");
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
        ("child: ", "review", Color::DarkGray),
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
    assert_eq!(
        value_colors(&definition, "Tag definition: ", "review"),
        vec![BLUE; 6]
    );
    assert_eq!(value_colors(&definition, "base: ", "urgent"), vec![RED; 6]);
    assert_eq!(
        value_colors(&definition, "children: ", "review"),
        vec![Color::DarkGray; 6]
    );
    Ok(())
}

#[test]
fn selected_wrapped_tags_pick_up_changed_colors_after_refresh() -> io::Result<()> {
    let review = Cell::new(Rgb(0, 0, 255));
    let load = |_: &str| Ok(document(review.get()));
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    for key in [Char('p'), Down] {
        browser.key(key, 5, false, &load);
    }
    for (rgb, color) in [(Rgb(0, 0, 255), BLUE), (Rgb(0, 255, 0), GREEN)] {
        review.set(rgb);
        browser.refresh(files(None), &load);
        let narrow = modal(&browser, 24)?;
        let colored = |fg| {
            narrow
                .area
                .positions()
                .filter(|&p| narrow[p].fg == fg)
                .map(|p| (p.y, narrow[p].symbol()))
                .collect::<Vec<_>>()
        };
        let urgent = colored(RED);
        let review = colored(color);
        assert_eq!(
            urgent.iter().map(|(_, c)| *c).collect::<String>(),
            "#urgent"
        );
        assert_eq!(
            review.iter().map(|(_, c)| *c).collect::<String>(),
            "#review"
        );
        assert!(urgent[0].0 < review.last().expect("review cells").0);
    }
    Ok(())
}
