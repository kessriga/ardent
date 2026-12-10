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
fn inspecting_a_node_label_shows_the_full_unexpanded_instance_template() -> io::Result<()> {
    let template = format!("$name {}END", "expanded later ".repeat(35));
    let load = |_: &str| {
        let mut doc = editing_document("unrelated")?;
        let row = &mut Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("fixture rows")[0];
        row.name = "label".into();
        row.value = "evaluated instance label".into();
        doc.declarations.insert((1, 0), "system.node.label".into());
        doc.expressions
            .insert((1, 0), PropertyExpression::Template(template.clone()));
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    browser.key(Down, 5, false, &load);
    browser.key(Char('p'), 5, false, &load);
    browser.select_inspector_path(&["system.node.label"], &load);
    browser.key(Char('p'), 5, false, &load);
    browser.select_inspector_path(&["system.property.template"], &load);
    browser.key(Char('e'), 5, false, &load);
    assert!(browser.property_cursor().expect("viewer").draft.is_none());
    let first = snapshot(&browser, 60, 12).0.join("\n");
    assert!(first.contains("template: $name"), "{first}");
    for _ in 0..100 {
        let (_, paging) = snapshot(&browser, 60, 12);
        if !paging.more {
            break;
        }
        browser.key(PageDown, paging.page_height, paging.more, &load);
    }
    let last = snapshot(&browser, 60, 12).0.join("\n");
    assert!(last.contains("END"), "{last}");
    Ok(())
}

#[test]
fn the_counter_tag_and_its_catalog_properties_show_their_declared_cel() -> io::Result<()> {
    let mut tags = Default::default();
    TagDefinitions::load_list_tags(&mut tags).map_err(io::Error::other)?;
    let mut definitions = TagDefinitions::default();
    definitions
        .resolve_formats(tags, Default::default())
        .map_err(io::Error::other)?;
    let catalog = Document::tag_catalog(
        TagCatalog {
            definitions,
            revision: "fixture".into(),
        },
        Default::default(),
        Default::default(),
    );
    let mut page = Page::new(catalog)?;
    let tag = "utils.check-counter";
    let tag_path = format!("Tags#utils/{tag}");
    for key in [
        "utils.check-counter.item-count",
        "utils.check-counter.checked-count",
    ] {
        let rule = page
            .document
            .tag_definitions
            .tag_expression(tag, key)
            .expect("declared calculation");
        let (source_key, text) = rule.source().expect("formula");
        assert_eq!(source_key, "system.property.formula");
        assert!(text.contains("children.filter("));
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
                .any(|field| field.0 == source_key && field.1.value == text)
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
                .any(|field| field.0 == source_key && field.1.value == text)
        );
        page.cursor = None;
    }
    Ok(())
}

#[test]
fn guarded_templates_keep_their_source_and_condition_on_tag_and_node_inspection() -> io::Result<()>
{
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
        properties[0].name = "type".into();
        properties[0].value = "markdown.list".into();
        properties[1].name = "label".into();
        properties[1].value = "list [2/3]".into();
        doc.outline.nodes[1].type_tag = "markdown.list".into();
        doc.declarations.insert((1, 0), "system.root.type".into());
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
            browser.select_inspector_path(&["system.root.type"], &load);
            browser.key(Char('t'), 5, false, &load);
        }
        browser.select_inspector_path(&[key], &load);
        browser.key(Char('p'), 5, false, &load);
        let cursor = browser.property_cursor().expect("viewer");
        let fields = &cursor.inspections.last().expect("label").fields;
        let first = fields
            .iter()
            .filter(|field| field.0.starts_with("system.property."))
            .take(2)
            .map(|field| field.0.as_str())
            .collect::<Vec<_>>();
        assert_eq!(first, ["system.property.template", "system.property.when"]);
        for (key, text) in [
            ("system.property.template", source),
            ("system.property.when", condition),
        ] {
            assert!(
                fields
                    .iter()
                    .any(|field| field.0 == key && field.1.value == text),
                "{key}"
            );
        }
        assert!(
            !fields
                .iter()
                .any(|field| field.0 == "system.property.formula")
        );
        browser.key(crossterm::event::KeyCode::Esc, 5, false, &load);
    }
    Ok(())
}
