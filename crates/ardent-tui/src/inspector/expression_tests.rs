use std::io;
use std::sync::Arc;

use ardent_core::project_tags::TagCatalog;
use ardent_core::tags::{FormatTag, PropertyExpression, TagDefinitions};
use crossterm::event::KeyCode::{Char, Down, PageDown};

use super::*;
use crate::Browser;
use crate::render::snapshot;
use crate::tests::{editing_document, files};

#[test]
fn selecting_an_interpolated_string_shows_its_full_instance_template() -> io::Result<()> {
    let template = format!("$name {}END", "expanded later ".repeat(35));
    let load = |_: &str| {
        let mut doc = editing_document("unrelated")?;
        let row = &mut Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("fixture rows")[0];
        row.name = "caption".into();
        row.value = "evaluated caption".into();
        doc.declarations.insert((1, 0), "badge.caption".into());
        doc.expressions
            .insert((1, 0), PropertyExpression::Template(template.clone()));
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    browser.key(Down, 5, false, &load);
    browser.key(Char('p'), 5, false, &load);
    browser.select_inspector_path(&["badge.caption"], &load);
    let selected = snapshot(&browser, 60, 12).0.join("\n");
    assert!(selected.contains("caption: $name"), "{selected}");
    for _ in 0..100 {
        let (_, paging) = snapshot(&browser, 60, 12);
        if !paging.more {
            break;
        }
        browser.key(PageDown, paging.page_height, paging.more, &load);
    }
    let last = snapshot(&browser, 60, 12).0.join("\n");
    assert!(last.contains("END"), "{last}");
    browser.key(Down, 5, false, &load);
    let unselected = snapshot(&browser, 80, 20).0.join("\n");
    assert!(
        unselected.contains("caption: evaluated caption"),
        "{unselected}"
    );
    Ok(())
}

#[test]
fn list_and_counter_properties_show_their_declared_cel() -> io::Result<()> {
    let mut tags = Default::default();
    TagDefinitions::load_list_tags(&mut tags).map_err(io::Error::other)?;
    let mut definitions = TagDefinitions::default();
    definitions
        .resolve_formats(tags, Default::default())
        .map_err(io::Error::other)?;
    let catalog = Document::tag_catalog(
        TagCatalog {
            results: Default::default(),
            definitions,
            revision: "fixture".into(),
        },
        Default::default(),
        Default::default(),
    );
    let mut page = Page::new(catalog)?;
    for (tag, key, expected) in [
        ("utils.li", "utils.li.index", "listPosition(node)"),
        (
            "utils.check-counter",
            "utils.check-counter.item-count",
            "children.filter(",
        ),
        (
            "utils.check-counter",
            "utils.check-counter.checked-count",
            "children.filter(",
        ),
    ] {
        let tag_path = format!("Tags#utils/{tag}");
        let rule = page
            .document
            .tag_definitions
            .tag_expression(tag, key)
            .expect("declared calculation");
        let text = rule.source();
        assert!(text.contains(expected));
        assert!(page.tree.reveal(&page.document.outline, &tag_path));
        page.show_properties();
        let cursor = page.cursor.as_ref().expect("tag properties");
        let inspection = cursor.inspections.last().expect("tag definition");
        let rows = page.fold_rows(cursor.list, Some(inspection.source()), &inspection.folds);
        let field = rows
            .iter()
            .find(|row| row.declaration.as_deref() == Some(key))
            .expect("count");
        assert_eq!(field.property.value, text);
        let selected = field.path.clone();
        let root = field.root;
        let inspection = page
            .cursor
            .as_mut()
            .expect("viewer")
            .inspections
            .last_mut()
            .expect("tag");
        inspection.row = root;
        inspection.folds.selected = selected;
        page.show_properties();
        let inspector = page
            .cursor
            .as_ref()
            .expect("viewer")
            .inspections
            .last()
            .expect("count declaration");
        assert!(
            inspector
                .fields
                .iter()
                .any(|field| field.0 == "system.property.formula" && field.1.value == text)
        );
        page.cursor = None;
        assert!(
            page.tree
                .reveal(&page.document.outline, &format!("{tag_path}/{key}"))
        );
        page.show_properties();
        let inspector = page
            .cursor
            .as_ref()
            .expect("viewer")
            .inspections
            .last()
            .expect("catalog property");
        assert!(
            inspector
                .fields
                .iter()
                .any(|field| field.0 == "system.property.formula" && field.1.value == text)
        );
        page.cursor = None;
    }
    Ok(())
}

#[test]
fn inspect_a_guarded_template_on_its_tag_and_node() -> io::Result<()> {
    let source = "$label [${checked-count}/${item-count}]";
    let condition = "node.properties['item-count'] != '0'";
    let rule = PropertyExpression::ConditionalTemplate {
        when: condition.into(),
        template: source.into(),
    };
    let key = "system.node.label";
    let mut base = FormatTag::default();
    base.computed.insert(
        key.into(),
        PropertyExpression::Template("base label".into()),
    );
    let mut tag = FormatTag {
        tags: vec!["markdown.base".into()],
        ..Default::default()
    };
    tag.computed.insert(key.into(), rule.clone());
    let mut definitions = TagDefinitions::default();
    definitions
        .resolve_formats(
            [
                ("markdown.base".into(), base),
                ("markdown.list".into(), tag),
            ]
            .into(),
            Default::default(),
        )
        .map_err(io::Error::other)?;
    assert_eq!(
        definitions.computed_label_for_edit("markdown.list", &[]),
        (source.to_owned(), Some(condition.to_owned()))
    );
    let load = |_: &str| {
        let mut doc = editing_document("unrelated")?;
        doc.tag_definitions = definitions.clone();
        let properties = Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("fixture rows");
        properties[0].name = "base".into();
        properties[0].value = "markdown.list".into();
        properties[1].name = "label".into();
        properties[1].value = "list [2/3]".into();
        doc.outline.nodes[1].type_tag = "markdown.list".into();
        doc.declarations.insert((1, 0), "system.root.base".into());
        doc.declarations.insert((1, 1), key.into());
        doc.expressions.insert((1, 1), rule.clone());
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    browser.key(Down, 5, false, &load);
    browser.key(Char('p'), 5, false, &load);
    for tag in [false, true] {
        if tag {
            browser.select_inspector_path(&["system.root.base"], &load);
            browser.key(Char('t'), 5, false, &load);
        }
        browser.select_inspector_path(&[key], &load);
        let selected = snapshot(&browser, 120, 45).0.join("\n");
        assert!(selected.contains(source), "{selected}");
        browser.key(Char('p'), 5, false, &load);
        let cursor = browser.property_cursor().expect("viewer");
        let fields = &cursor.inspections.last().expect("label").fields;
        assert!(
            fields
                .iter()
                .any(|field| field.0 == "system.property.formula" && field.1.value.is_empty())
        );
        assert!(fields.iter().all(
            |field| field.0 != "system.property.template" && field.0 != "system.property.when"
        ));
        browser.key(crossterm::event::KeyCode::Esc, 5, false, &load);
    }
    Ok(())
}
