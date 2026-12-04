use std::io;
use std::sync::Arc;

use ardent_core::outline::ScannedNode;
use ardent_core::tags::FormatTag;
use ardent_core::theme::Rgb;

use super::*;
use crate::tests::scanned_document;

fn scanned(kind: &str, name: &str, children: Vec<ScannedNode>) -> ScannedNode {
    ScannedNode {
        kind: kind.into(),
        label: name.into(),
        declared_name: true,
        range: 0..0,
        label_ranges: Vec::new(),
        children,
    }
}

fn function_document(show_where: bool) -> Document {
    let children = vec![
        scanned("where", "where", vec![]),
        scanned("fn", "helper", vec![]),
        scanned("fn", "helper", vec![]),
        scanned("annotation", "note", vec![]),
    ];
    let mut doc = scanned_document(
        "rust",
        "sample.rs",
        String::new(),
        &[scanned("fn", "outer", children)],
    );
    let schema = |bases: &[&str], children: &[&str]| FormatTag {
        base: bases.iter().copied().map(String::from).collect(),
        children: children.iter().copied().map(String::from).collect(),
        ..FormatTag::default()
    };
    doc.tag_definitions.extend_format_metadata(
        [
            ("rust.base".into(), schema(&["root"], &["where"])),
            ("rust.fn".into(), schema(&["rust.base"], &["helper"])),
            ("rust.where".into(), schema(&["root"], &[])),
            ("layout".into(), schema(&["tag"], &["note"])),
            ("review".into(), schema(&["tag"], &["helper"])),
        ]
        .into(),
    );
    if !show_where {
        doc.hidden_empty_nodes.insert(2);
    }
    for (node, rows) in [
        (1, vec![("root.type", "rust.fn"), ("root.tags", "#layout")]),
        (
            2,
            vec![
                ("root.type", "rust.where"),
                ("root.tags", "#review"),
                (
                    "root.show-when-empty",
                    if show_where { "true" } else { "false" },
                ),
                ("legacy.owner", "Ada"),
            ],
        ),
        (
            3,
            vec![
                ("root.type", "rust.fn"),
                ("root.description", "first helper"),
            ],
        ),
        (
            4,
            vec![
                ("root.type", "rust.fn"),
                ("root.description", "second helper"),
            ],
        ),
        (
            5,
            vec![
                ("root.type", "root"),
                ("root.tags", "#review"),
                ("root.show-when-empty", "true"),
            ],
        ),
    ] {
        let properties = Arc::make_mut(&mut doc.properties).entry(node).or_default();
        for (index, (key, value)) in rows.into_iter().enumerate() {
            doc.declarations.insert((node, index), key.into());
            properties.push(property(
                key.rsplit('.').next().expect("local name"),
                value.into(),
            ));
        }
    }
    doc.tags.insert(1, vec![("layout".into(), Rgb(0, 0, 0))]);
    doc.tags.insert(5, vec![("review".into(), Rgb(0, 0, 0))]);
    doc.tags.insert(2, vec![("review".into(), Rgb(0, 0, 0))]);
    doc
}

fn rows(page: &Page) -> Vec<Row<'_>> {
    let cursor = page.cursor.as_ref().expect("properties open");
    page.fold_rows(cursor.list, None, &cursor.folds)
}

fn select(page: &mut Page, name: &str, value: &str) {
    loop {
        let visible = rows(page);
        let cursor = page.cursor.as_ref().expect("properties open");
        let index = cursor.folds.position(&visible, cursor.row);
        if visible[index].property.name == name && visible[index].property.value == value {
            return;
        }
        assert!(index + 1 < visible.len(), "missing {name}: {value}");
        page.navigate_property(Action::Next);
    }
}

fn function_view(show_where: bool) -> io::Result<Page> {
    let mut page = Page::new(function_document(show_where))?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    page.navigate_property(Action::Unfold);
    Ok(page)
}

#[test]
fn hidden_child_uses_its_own_type_tags_visibility_and_declarations() -> io::Result<()> {
    let mut page = function_view(false)?;
    page.tree.navigate(Action::Unfold);
    assert!(!page.tree.visible().any(|i| i == 2));
    select(&mut page, "children", "where, helper.1, helper.2");
    page.navigate_property(Action::Unfold);
    select(&mut page, "", "where");
    page.navigate_property(Action::Unfold);
    select(&mut page, "type", "rust.where");
    page.navigate_property(Action::Unfold);
    select(&mut page, "show-when-empty", "false");
    assert_eq!(page.tree.selected, 1);
    // Keep the open child and its selected property through a change to the child's own value.
    let mut refreshed = Page::new(function_document(true))?;
    refreshed.restore(page);
    let cursor = refreshed.cursor.as_ref().expect("retained cursor");
    let visible = rows(&refreshed);
    let selected = &visible[cursor.folds.position(&visible, cursor.row)];
    assert_eq!(
        (selected.property.value.as_str(), selected.node_property),
        ("true", Some((2, 2)))
    );
    refreshed.show_properties();
    assert_eq!(
        refreshed
            .cursor
            .as_ref()
            .and_then(|c| c.inspections.last())
            .map(|e| e.subject.title())
            .as_deref(),
        Some("root.show-when-empty")
    );
    refreshed.cursor.as_mut().expect("cursor").inspections.pop();
    select(&mut refreshed, "owner", "Ada");
    refreshed.show_properties();
    assert_eq!(
        refreshed
            .cursor
            .as_ref()
            .and_then(|c| c.inspections.last())
            .map(|e| e.subject.title())
            .as_deref(),
        Some("legacy.owner")
    );
    Ok(())
}

#[test]
fn direct_children_keep_concrete_paths_and_values_on_refresh() -> io::Result<()> {
    let mut page = Page::new(function_document(false))?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    select(&mut page, "children", "where, helper.1, helper.2");
    page.navigate_property(Action::Unfold);
    select(&mut page, "", "where");
    page.navigate_property(Action::Unfold);
    select(&mut page, "show-when-empty", "false");
    let mut refreshed = Page::new(function_document(true))?;
    refreshed.restore(page);
    let cursor = refreshed.cursor.as_ref().expect("viewer");
    let visible = rows(&refreshed);
    let selected = &visible[cursor.folds.position(&visible, cursor.row)];
    assert_eq!(selected.path[0], "@children/rust.fn");
    assert_eq!(selected.node_property, Some((2, 2)));
    assert_eq!(selected.property.value, "true");
    Ok(())
}

#[test]
fn repeated_children_keep_their_own_rows_without_tag_definition_metadata() -> io::Result<()> {
    let mut page = function_view(false)?;
    assert!(!rows(&page).iter().any(|r| matches!(
        r.property.name.as_str(),
        "base" | "properties" | "allow-custom-children"
    )));
    select(&mut page, "children", "where, helper.1, helper.2");
    page.navigate_property(Action::Unfold);
    for (index, helper, description) in [
        (3, "helper.1", "first helper"),
        (4, "helper.2", "second helper"),
    ] {
        select(&mut page, "", helper);
        page.navigate_property(Action::Unfold);
        select(&mut page, "type", "rust.fn");
        page.navigate_property(Action::Unfold);
        assert!(rows(&page).iter().any(|row| {
            row.path.contains(&page.document.outline.nodes[index].path)
                && row.property.value == description
        }));
        select(&mut page, "description", description);
    }
    Ok(())
}

#[test]
fn assigned_tag_children_follow_the_node_that_carries_the_tag() -> io::Result<()> {
    let mut page = function_view(false)?;
    page.navigate_property(Action::Fold);
    for (name, value) in [
        ("tags", "#layout"),
        ("tag", "layout"),
        ("children", "note"),
        ("", "note"),
        ("tags", "#review"),
        ("tag", "review"),
    ] {
        select(&mut page, name, value);
        page.navigate_property(Action::Unfold);
    }
    // The function has two helpers. The review tag on its note has no concrete helper child.
    assert!(
        !rows(&page)
            .iter()
            .any(|r| r.property.value.starts_with("helper"))
    );
    Ok(())
}

#[test]
fn shared_values_follow_the_first_owning_tag_and_keep_their_edit_target_across_refresh()
-> io::Result<()> {
    use ardent_core::config::Config;
    use ardent_core::properties::EditKind;
    let document = |order: [&str; 2]| {
        let mut doc = function_document(false);
        doc.tag_definitions = Config::from_yaml("schema: 1\ntag-definitions:\n  issue: {base: [tag], color: '#dddddd', properties: {priority: integer}}\n  urgent: {base: [issue], color: '#ff0000'}\n  review: {base: [issue], color: '#00ff00', properties: {priority: integer, reviewer: string}}").expect("tag definitions").tag_definitions;
        doc.tags
            .insert(1, order.map(|id| (id.into(), Rgb(1, 2, 3))).into());
        let properties = Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("function");
        properties[1].value = order.map(|id| format!("#{id}")).join(" ");
        for (key, name, value) in [
            ("root.show-when-empty", "show-when-empty", "true"),
            ("rust.fn.modifier.visibility", "visibility", "pub"),
            ("issue.priority", "issue.priority", "3"),
            ("review.priority", "review.priority", "1"),
            ("@computed.deadline", "deadline", "Friday"),
        ] {
            let at = (1, properties.len());
            properties.push(property(name, value.into()));
            doc.declarations.insert(at, key.into());
            if key.ends_with(".priority") {
                doc.edits.insert(
                    at,
                    EditTarget {
                        kind: EditKind::Stored,
                        file: "sample.rs".into(),
                        node: doc.outline.nodes[1].path.clone(),
                        plugin: "@tags".into(),
                        entry: "example".into(),
                        field: key.into(),
                        row_name: name.into(),
                        original: value.into(),
                    },
                );
            }
        }
        doc
    };
    let mut page = Page::new(document(["urgent", "review"]))?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    assert_eq!(
        rows(&page)
            .iter()
            .map(|r| r.property.name.as_str())
            .collect::<Vec<_>>(),
        [
            "type",
            "tags",
            "show-when-empty",
            "visibility",
            "children",
            "issue.priority",
            "review.priority",
            "deadline"
        ]
    );
    assert_eq!(
        rows(&page)
            .iter()
            .filter_map(|row| row
                .section
                .as_deref()
                .map(|section| (section, row.property.name.as_str())))
            .collect::<Vec<_>>(),
        [
            ("#rust.fn", "visibility"),
            ("#urgent", "issue.priority"),
            ("#review", "review.priority"),
            ("Computed", "deadline")
        ]
    );
    page.navigate_property(Action::Unfold);
    assert_eq!(
        rows(&page)
            .iter()
            .filter(|row| row.root == 0)
            .map(|row| row.property.value.as_str())
            .collect::<Vec<_>>(),
        ["rust.fn", "true", "pub"]
    );
    for (name, value) in [
        ("tags", "#urgent #review"),
        ("tag", "urgent"),
        ("tag", "review"),
    ] {
        select(&mut page, name, value);
        page.navigate_property(Action::Unfold);
    }
    let visible = rows(&page);
    for (key, owner) in [("issue.priority", "urgent"), ("review.priority", "review")] {
        let matches = visible
            .iter()
            .filter(|row| row.declaration.as_deref() == Some(key))
            .collect::<Vec<_>>();
        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].path, ["root.tags", owner, key]);
        assert_eq!(matches[1].path, [key]);
        let target = matches[0]
            .edit_target(&page.document)
            .expect("editable grouped value");
        assert_eq!(target.field, key);
        assert_eq!(matches[1].edit_target(&page.document), Some(target));
    }
    page.navigate_property(Action::Previous);
    assert_eq!(
        page.cursor.as_ref().expect("selected value").folds.selected,
        ["root.tags", "urgent", "issue.priority"]
    );
    let mut reordered = Page::new(document(["review", "urgent"]))?;
    reordered.restore(page);
    let cursor = reordered.cursor.as_ref().expect("restored selection");
    assert_eq!(
        cursor.folds.selected,
        ["root.tags", "review", "issue.priority"]
    );
    assert_eq!(reordered.selected_node_property(cursor), Some((1, 4)));
    let count = rows(&reordered).len();
    for _ in 0..count {
        if reordered
            .cursor
            .as_ref()
            .expect("flat cursor")
            .folds
            .selected
            == ["issue.priority"]
        {
            break;
        }
        reordered.navigate_property(Action::Next);
    }
    assert_eq!(
        reordered
            .cursor
            .as_ref()
            .expect("flat cursor")
            .folds
            .selected,
        ["issue.priority"]
    );
    let mut again = Page::new(document(["urgent", "review"]))?;
    again.restore(reordered);
    let cursor = again.cursor.as_ref().expect("flat selection");
    assert_eq!(cursor.folds.selected, ["issue.priority"]);
    assert_eq!(again.selected_node_property(cursor), Some((1, 4)));
    Ok(())
}

#[test]
fn refresh_keeps_a_child_value_when_its_owning_tag_changes() -> io::Result<()> {
    use ardent_core::tags::{MemberDefinition, ValueType};
    let document = |order: [&str; 2]| {
        let mut doc = function_document(false);
        let shared = FormatTag {
            base: vec!["tag".into()],
            properties: [(
                "priority".into(),
                MemberDefinition::Type(ValueType::Integer),
            )]
            .into_iter()
            .collect(),
            ..FormatTag::default()
        };
        let inheritor = FormatTag {
            base: vec!["shared".into()],
            ..FormatTag::default()
        };
        doc.tag_definitions.extend_format_metadata(
            [
                ("shared".into(), shared),
                ("urgent".into(), inheritor.clone()),
                ("later".into(), inheritor),
            ]
            .into(),
        );
        let properties = Arc::make_mut(&mut doc.properties)
            .get_mut(&2)
            .expect("where node");
        doc.declarations
            .insert((2, properties.len()), "shared.priority".into());
        properties.push(property("priority", "2".into()));
        properties[1].value = order.map(|id| format!("#{id}")).join(" ");
        doc.tags
            .insert(2, order.map(|id| (id.into(), Rgb(1, 2, 3))).into());
        doc
    };
    let mut page = Page::new(document(["urgent", "later"]))?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    for (name, value) in [
        ("type", "rust.fn"),
        ("children", "where, helper.1, helper.2"),
        ("", "where"),
        ("tags", "#urgent #later"),
        ("tag", "urgent"),
    ] {
        select(&mut page, name, value);
        page.navigate_property(Action::Unfold);
    }
    select(&mut page, "priority", "2");
    let mut refreshed = Page::new(document(["later", "urgent"]))?;
    refreshed.restore(page);
    let cursor = refreshed.cursor.as_ref().expect("retained cursor");
    assert_eq!(refreshed.selected_node_property(cursor), Some((2, 4)));
    assert!(
        cursor
            .folds
            .selected
            .ends_with(&["later".into(), "shared.priority".into()])
    );
    let child_path = refreshed.document.outline.nodes[2].path.clone();
    let count = rows(&refreshed).len();
    for _ in 0..count {
        if refreshed
            .cursor
            .as_ref()
            .expect("child")
            .folds
            .selected
            .ends_with(&[child_path.clone(), "shared.priority".into()])
        {
            break;
        }
        refreshed.navigate_property(Action::Next);
    }
    let flat = refreshed
        .cursor
        .as_ref()
        .expect("child")
        .folds
        .selected
        .clone();
    assert!(flat.ends_with(&[child_path, "shared.priority".into()]));
    let mut again = Page::new(document(["urgent", "later"]))?;
    again.restore(refreshed);
    let cursor = again.cursor.as_ref().expect("child's flat selection");
    assert_eq!(cursor.folds.selected, flat);
    assert_eq!(again.selected_node_property(cursor), Some((2, 4)));
    Ok(())
}

#[test]
fn folding_a_tag_that_lost_its_last_value_returns_to_the_tags_list() -> io::Result<()> {
    let mut page = function_view(false)?;
    for (name, value) in [("tags", "#layout"), ("tag", "layout")] {
        select(&mut page, name, value);
        page.navigate_property(Action::Unfold);
    }
    let mut doc = function_document(false);
    doc.tag_definitions.extend_format_metadata(
        [(
            "layout".into(),
            FormatTag {
                base: vec!["tag".into()],
                ..FormatTag::default()
            },
        )]
        .into(),
    );
    let mut refreshed = Page::new(doc)?;
    refreshed.restore(page);
    let cursor = refreshed.cursor.as_ref().expect("selected tag");
    assert_eq!(cursor.folds.selected, ["root.tags", "layout"]);
    let visible = rows(&refreshed);
    assert!(!visible[cursor.folds.position(&visible, cursor.row)].expandable());
    refreshed.navigate_property(Action::Fold);
    assert_eq!(
        refreshed
            .cursor
            .as_ref()
            .expect("selected list")
            .folds
            .selected,
        ["root.tags"]
    );
    Ok(())
}

#[test]
fn numbered_and_declared_child_names_remain_uncolored() -> io::Result<()> {
    use ardent_core::config::Config;

    let mut doc = function_document(false);
    doc.tag_definitions = Config::from_yaml(
        "schema: 1\ntag-definitions:\n  helper: {base: [tag], color: '#123456', children: ['🍎, note', helper]}",
    ).map_err(io::Error::other)?.tag_definitions;
    doc.tag_definitions.extend_format_metadata(
        [(
            "rust.fn".into(),
            FormatTag {
                base: vec!["root".into()],
                children: vec!["where".into(), "helper".into()],
                ..Default::default()
            },
        )]
        .into(),
    );
    let mut page = Page::new(doc)?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    page.navigate_property(Action::Unfold);
    let colored = |page: &Page, name: &str, value: &str| {
        let visible = rows(page);
        let row = visible
            .iter()
            .find(|row| row.property.name == name && row.property.value == value)
            .expect("visible row");
        row.value_tag_colors(&page.document)
    };
    assert!(colored(&page, "children", "where, helper.1, helper.2").is_empty());
    select(&mut page, "children", "where, helper.1, helper.2");
    page.navigate_property(Action::Unfold);
    assert!(colored(&page, "", "helper.2").is_empty());
    select(&mut page, "", "helper.2");
    page.navigate_property(Action::Unfold);
    assert!(colored(&page, "description", "second helper").is_empty());

    let catalog = page.fold_rows(
        PropertyList::Modal,
        Some(InspectionRows::Tag("helper")),
        &Folds::default(),
    );
    let children = catalog
        .iter()
        .find(|row| row.property.name == "children")
        .expect("required child names");
    assert!(children.value_tag_colors(&page.document).is_empty());
    Ok(())
}
