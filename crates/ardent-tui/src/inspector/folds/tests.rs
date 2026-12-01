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
            ("layout".into(), schema(&["tag"], &["where"])),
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
    select(&mut page, "children", "where, helper");
    page.navigate_property(Action::Unfold);
    select(&mut page, "child", "where");
    page.navigate_property(Action::Unfold);
    select(&mut page, "type", "rust.where");
    select(&mut page, "tags", "#review");
    page.navigate_property(Action::Unfold);
    select(&mut page, "tag", "review");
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
            .map(|e| e.key.as_str()),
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
            .map(|e| e.key.as_str()),
        Some("legacy.owner")
    );
    Ok(())
}

#[test]
fn repeated_children_keep_their_own_rows_and_metadata_only_references_have_no_owner()
-> io::Result<()> {
    let mut page = function_view(false)?;
    select(&mut page, "base", "rust.base");
    page.navigate_property(Action::Unfold);
    select(&mut page, "tag", "rust.base");
    page.navigate_property(Action::Unfold);
    select(&mut page, "children", "where");
    page.navigate_property(Action::Unfold);
    select(&mut page, "child", "where");
    let old_len = rows(&page).len();
    page.navigate_property(Action::Unfold);
    assert_eq!(rows(&page).len(), old_len);

    select(&mut page, "children", "where, helper");
    page.navigate_property(Action::Unfold);
    for (index, helper, description) in [
        (3, "helper.1", "first helper"),
        (4, "helper.2", "second helper"),
    ] {
        select(&mut page, "child", helper);
        page.navigate_property(Action::Unfold);
        select(&mut page, "type", "rust.fn");
        page.navigate_property(Action::Unfold);
        assert!(rows(&page).iter().any(|row| {
            row.path.contains(&page.document.outline.nodes[index].path)
                && row.property.name == "allow-custom-children"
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
        ("children", "where"),
        ("child", "where"),
        ("tags", "#review"),
        ("tag", "review"),
        ("children", "helper"),
    ] {
        select(&mut page, name, value);
        page.navigate_property(Action::Unfold);
    }
    // The function has two helpers. Its where node has no such child.
    select(&mut page, "child", "helper");
    let count = rows(&page).len();
    page.navigate_property(Action::Unfold);
    assert_eq!(rows(&page).len(), count);
    Ok(())
}
