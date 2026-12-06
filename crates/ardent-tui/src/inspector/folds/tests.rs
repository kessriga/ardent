use std::io;
use std::sync::Arc;

use ardent_core::outline::ScannedNode;
use ardent_core::tags::FormatTag;
use ardent_core::theme::Rgb;

use super::*;
use crate::tests::scanned_document;

#[test]
fn set_property_and_its_arguments_show_transitively_inherited_declarations() {
    let schema = ardent_core::config::Config::from_yaml(
        "schema: 1
tag-definitions:
  audit: {color: '#abcdef', properties: {note: string, actions: string}}
  reviewed: {color: '#123456', tags: [audit]}
tag-extensions:
  action: {tags: [{tag: reviewed, required: false}]}
  argument: {tags: [reviewed]}
  property: {tags: [reviewed]}",
    )
    .expect("valid declarations")
    .tag_definitions;
    let tag = tag_fields(
        "reviewed",
        schema.inspect_tag("reviewed").expect("reviewed"),
        &schema,
    );
    assert!(
        tag.iter()
            .any(|f| f.0 == "audit.actions" && f.1.name == "audit.actions")
    );
    assert!(tag.iter().any(|f| f.0 == "actions" && f.2.is_none()));
    let tag_type = tag_fields("tag", schema.inspect_tag("tag").expect("tag"), &schema);
    assert!(tag_type.iter().any(|f| f.2.as_deref() == Some("tag.final")));
    let actions = actions::declarations(
        ActionOwner::Tag("root".into()),
        &schema
            .action_declarations("root", &[])
            .expect("root grants"),
        &schema,
    );
    let set = actions
        .iter()
        .find(|f| f.0 == "set-property")
        .expect("set property");
    let Contents::Action(_, fields) = &set.3 else {
        unreachable!()
    };
    let assert_fields = |fields: &[Field]| {
        for (key, value) in [("tag.final", "true"), ("audit.note", "")] {
            assert!(
                fields
                    .iter()
                    .any(|f| f.2.as_deref() == Some(key) && f.1.value == value)
            );
        }
    };
    assert_fields(fields);
    let Contents::Fields(arguments) = &fields
        .iter()
        .find(|f| f.2.as_deref() == Some("action.arguments"))
        .expect("arguments")
        .3
    else {
        unreachable!()
    };
    let Contents::Argument(_, fields) = &arguments[0].3 else {
        unreachable!()
    };
    assert_fields(fields);
    assert!(
        fields
            .iter()
            .any(|f| f.2.as_deref() == Some("root.tags") && f.1.value == "#reviewed")
    );
    assert_fields(&property_fields(
        schema
            .property_definition("action.enabled")
            .expect("enabled"),
        "action.enabled",
        &schema,
    ));
}

#[test]
fn move_arguments_stay_fixed_when_only_one_placement_is_offered() {
    use crate::instance_actions::InspectorAction;
    use ardent_core::actions::{AvailableActions, MoveDirection, SiblingPlacement};

    let target = "guide.md#Guide/Details";
    let offered = InspectorAction::explain(
        target,
        AvailableActions {
            moves: vec![SiblingPlacement {
                direction: MoveDirection::Before,
                sibling: "guide.md#Guide/Install".into(),
            }],
            ..Default::default()
        },
    );
    let rows = actions::instances(
        ActionOwner::Instance {
            node: target.into(),
            tag: "root".into(),
        },
        offered.iter(),
        &TagDefinitions::default(),
    );
    let Contents::Action(_, fields) = &rows[0].3 else {
        unreachable!()
    };
    let field = |key| fields.iter().find(|f| f.0 == key).expect("action field");
    assert!(fields.iter().all(|f| f.0 != "offered"));
    let Contents::Fields(inputs) = &field("action.arguments").3 else {
        unreachable!()
    };
    let Contents::Argument(_, direction) = &inputs[0].3 else {
        unreachable!()
    };
    assert!(
        direction
            .iter()
            .any(|f| f.0 == "argument.allowed-values" && f.1.value == "before, after")
    );
    let Contents::Argument(_, sibling) = &inputs[1].3 else {
        unreachable!()
    };
    assert!(
        sibling
            .iter()
            .any(|f| f.0 == "argument.value-type" && f.1.value == "NodePath")
    );
    assert!(
        sibling
            .iter()
            .any(|f| f.0 == "argument.required" && f.1.value == "true")
    );
    assert!(!sibling.iter().any(|f| f.0 == "argument.allowed-values"));
}

#[test]
fn selecting_a_long_node_path_keeps_one_row_until_unfolded() -> io::Result<()> {
    use crate::inspector::{Inspection, InspectionOrigin, InspectionSubject};
    use crate::instance_actions::InspectorAction;
    use crate::render::snapshot;
    use crate::tests::files;
    use crate::{Browser, Screen};
    use ardent_core::actions::AvailableActions;
    use crossterm::event::KeyCode::Char;

    let path = "markdown/shift-log.md#North Pier shift log/Evening shift/East ladder/list.1/item.3";
    let offers = InspectorAction::explain(
        path,
        AvailableActions {
            delete: Some(path.into()),
            ..Default::default()
        },
    );
    let owner = ActionOwner::Instance {
        node: path.into(),
        tag: "root".into(),
    };
    let actions = actions::instances(owner.clone(), offers.iter(), &TagDefinitions::default());
    let Contents::Action(_, fields) = &actions[0].3 else {
        unreachable!()
    };
    let load = |_: &str| Ok(function_document(false));
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    let Screen::Outline(page) = &mut browser.opened.as_mut().expect("opened file").screen else {
        unreachable!()
    };
    page.show_properties();
    page.cursor
        .as_mut()
        .expect("property viewer")
        .inspections
        .push(Inspection {
            subject: InspectionSubject::Action {
                label: "@delete-node".into(),
                key: "delete-node".into(),
                owner,
            },
            origin: InspectionOrigin::Fold(Vec::new()),
            row: fields
                .iter()
                .position(|f| f.0 == "node-path")
                .expect("node-path"),
            fields: fields.clone(),
            folds: Folds::default(),
            value: Default::default(),
        });
    let screen = |browser: &Browser| snapshot(browser, 66, 28).0.join("\n");
    let compact = screen(&browser);
    let row = compact
        .lines()
        .find(|line| line.contains("node-path:"))
        .expect("path row");
    assert!(
        row.contains("markdown/shift-log.md#") && row.contains('…'),
        "{row}"
    );
    assert!(!compact.contains("item.3"));
    browser.key(Char('l'), 12, false, &load);
    let expanded = screen(&browser);
    assert!(expanded.contains("item.3"), "{expanded}");
    browser.key(Char('h'), 12, false, &load);
    assert_eq!(screen(&browser), compact);
    Ok(())
}

#[test]
fn delete_properties_explain_the_subtree_once() {
    use crate::instance_actions::InspectorAction;
    use ardent_core::actions::AvailableActions;

    let target = "book.md#Chapter";
    let offered = InspectorAction::explain(
        target,
        AvailableActions {
            delete: Some(target.into()),
            ..Default::default()
        },
    );
    let rows = actions::instances(
        ActionOwner::Instance {
            node: target.into(),
            tag: "root".into(),
        },
        offered.iter(),
        &TagDefinitions::default(),
    );
    let Contents::Action(_, fields) = &rows[0].3 else {
        unreachable!()
    };
    let value = |name: &str| {
        fields
            .iter()
            .find(|f| f.0 == name)
            .map(|f| f.1.value.as_str())
    };
    assert_eq!(
        value("root.description"),
        Some("Deletes the node and its descendants from the source file.")
    );
    assert_eq!(value("action.arguments"), Some(""));
    assert_eq!(value("signature"), None);
    assert_eq!(value("scope"), None);
}

#[test]
fn primary_edit_label_distinguishes_a_format_name_from_root_name() {
    use ardent_core::actions::{ArgumentEditor, NodeEditDeclaration};
    use ardent_core::tags::{MemberDefinition, ValueType};

    let mut definitions = TagDefinitions::default();
    let tag = FormatTag {
        properties: [("name".into(), MemberDefinition::Type(ValueType::String))]
            .into_iter()
            .collect(),
        edit_action: Some(NodeEditDeclaration {
            action: PrimaryAction::SetProperty("sample.param.name".into()),
            editor: ArgumentEditor::SingleLine,
        }),
        ..Default::default()
    };
    definitions.extend_format_metadata([("sample.param".into(), tag)].into());
    let metadata = definitions
        .inspect_tag("sample.param")
        .expect("parameter tag");
    let fields = tag_fields("sample.param", metadata, &definitions);
    let (_, edit, _, _) = fields
        .iter()
        .find(|(id, ..)| id == "tag.edit-action")
        .expect("primary edit");
    assert_eq!(edit.value, "@set-property param.name");
}

#[test]
fn format_catalog_exposes_empty_allowed_types_without_granting_a_choice() {
    for id in ["rust.body", "markdown.heading"] {
        let mut definitions = TagDefinitions::default();
        definitions.extend_format_metadata([(id.into(), FormatTag::default())].into());
        let tag = definitions.inspect_tag(id).expect("format tag");
        let fields = tag_fields(id, tag, &definitions);
        let actions = fields.iter().find(|f| f.0 == "actions").expect("actions");
        let Contents::Fields(groups) = &actions.3 else {
            unreachable!()
        };
        let create = groups
            .iter()
            .find(|f| f.0 == "create-node")
            .expect("create-node");
        let Contents::Action(_, properties) = &create.3 else {
            unreachable!()
        };
        let inputs = properties
            .iter()
            .find(|f| f.0 == "action.arguments")
            .expect("arguments");
        let Contents::Fields(entries) = &inputs.3 else {
            unreachable!()
        };
        let Contents::Argument(_, selector) = &entries[0].3 else {
            unreachable!()
        };
        let allowed = selector
            .iter()
            .find(|f| f.0 == "argument.allowed-values")
            .expect("allowed types");
        assert_eq!(allowed.2.as_deref(), Some("argument.allowed-values"));
        assert!(allowed.1.value.is_empty());
        assert!(matches!(allowed.3, Contents::Scalar));
    }
}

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
    let schema = |prototypes: &[&str], children: &[&str]| FormatTag {
        tags: prototypes.iter().copied().map(Into::into).collect(),
        children: children.iter().copied().map(String::from).collect(),
        ..FormatTag::default()
    };
    doc.tag_definitions.extend_format_metadata(
        [
            ("rust.base".into(), schema(&[], &["where"])),
            ("rust.fn".into(), schema(&["rust.base"], &["helper"])),
            ("rust.where".into(), schema(&[], &[])),
            ("layout".into(), schema(&[], &["note"])),
            ("review".into(), schema(&[], &["helper"])),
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
fn nested_and_section_actions_keep_their_grantors_folds_and_child_selection() {
    use crate::{Browser, Screen, tests::files};
    use ardent_core::config::Config;

    fn page(browser: &mut Browser) -> &mut Page {
        let Screen::Outline(page) = &mut browser.opened.as_mut().expect("open file").screen else {
            unreachable!()
        };
        page
    }
    fn focus(page: &mut Page, path: &[&str]) {
        let visible = rows(page);
        let target = visible
            .iter()
            .position(|row| row.path == path)
            .expect("visible row");
        let cursor = page.cursor.as_ref().expect("open viewer");
        let current = cursor.folds.position(&visible, cursor.row);
        for _ in 0..current.abs_diff(target) {
            page.navigate_property(if current < target {
                Action::Next
            } else {
                Action::Previous
            });
        }
    }
    fn unfold(page: &mut Page, path: &[&str]) {
        focus(page, path);
        page.navigate_property(Action::Unfold);
    }
    let load = |_: &str| {
        let mut doc = function_document(false);
        doc.tag_definitions = Config::from_yaml(
            "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  layout: {color: '#123456', actions: [[create-node, rust.fn]]}",
        ).expect("project tag").tag_definitions;
        doc.tag_definitions.extend_format_metadata(
            ["rust.fn", "rust.where"]
                .map(|tag| (tag.into(), FormatTag::default()))
                .into(),
        );
        Ok(doc)
    };
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    page(&mut browser).tree.navigate(Action::Next);
    page(&mut browser).show_properties();
    assert!(browser.poll_instance_actions());
    let subject = page(&mut browser);
    unfold(subject, &["root.type"]);
    unfold(subject, &["root.tags"]);
    unfold(subject, &["root.tags", "layout"]);
    for (prefix, section, action, grantor) in [
        (
            vec!["root.type"],
            "@actions/rust.fn",
            "set-property",
            "root",
        ),
        (
            vec!["root.tags", "layout"],
            "@actions/layout",
            "create-node",
            "layout",
        ),
    ] {
        for mut path in [prefix, vec![]] {
            path.push(section);
            let mut item_path = path.clone();
            item_path.push(action);
            assert!(!rows(subject).iter().any(|row| row.path == item_path));
            unfold(subject, &path);
            path.push(action);
            unfold(subject, &path);
            path.push("action.granted-by");
            let visible = rows(subject);
            let row = visible
                .iter()
                .find(|row| row.path == path)
                .expect("grantor row");
            assert_eq!(row.property.value, grantor);
            assert!(
                visible
                    .iter()
                    .filter(|row| row.path.len() > 1)
                    .all(|row| row.section.is_none())
            );
        }
    }
    let child = subject.document.outline.nodes[2].path.clone();
    let mut child_path = vec!["@children/rust.fn"];
    unfold(subject, &child_path);
    child_path.push(&child);
    unfold(subject, &child_path);
    child_path.push("root.type");
    unfold(subject, &child_path);
    assert!(browser.poll_instance_actions());
    child_path.push("@actions/rust.where");
    unfold(page(&mut browser), &child_path);
    child_path.push("set-property");
    unfold(page(&mut browser), &child_path);
    for name in ["action.arguments", "property"] {
        child_path.push(name);
        unfold(page(&mut browser), &child_path);
    }
    child_path.push("argument.allowed-values");
    unfold(page(&mut browser), &child_path);
    let child_name = format!("root.name on {child}");
    child_path.push(&child_name);
    unfold(page(&mut browser), &child_path);
    child_path.push("enabled");
    focus(page(&mut browser), &child_path);
    browser.refresh(files(None), &load);
    assert!(browser.poll_instance_actions());
    assert!(browser.poll_instance_actions());
    assert_eq!(
        page(&mut browser)
            .cursor
            .as_ref()
            .expect("restored viewer")
            .folds
            .selected,
        child_path
    );
    assert!(!browser.poll_instance_actions());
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
    assert!(
        !rows(&page)
            .iter()
            .any(|r| matches!(r.property.name.as_str(), "base" | "properties" | "final"))
    );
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
        ("", "#layout"),
        ("children", "note"),
        ("", "note"),
        ("tags", "#review"),
        ("", "#review"),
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
fn the_node_owns_its_local_fields_and_computed_overrides() -> io::Result<()> {
    let mut doc = function_document(false);
    let properties = Arc::make_mut(&mut doc.properties)
        .get_mut(&1)
        .expect("function");
    let index = properties.len();
    properties.push(property("memo", "a local value".into()));
    properties.push(property("deadline", "Friday".into()));
    doc.declarations.insert(
        (1, index + 1),
        format!("@node/{}.@computed.deadline", doc.outline.nodes[1].path),
    );
    let mut page = Page::new(doc)?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    let visible = rows(&page);
    let own = visible
        .iter()
        .position(|row| row.section.as_deref() == Some("outer"))
        .expect("divider names the function");
    assert!(
        visible[..own]
            .iter()
            .any(|row| row.section.as_deref() == Some("#rust.fn"))
    );
    assert_eq!(
        visible[own..]
            .iter()
            .map(|row| row.property.name.as_str())
            .collect::<Vec<_>>(),
        ["memo", "deadline"]
    );
    assert!(visible[own + 1].section.is_none());
    Ok(())
}

#[test]
fn shared_values_follow_the_first_owning_tag_and_keep_their_edit_target_across_refresh()
-> io::Result<()> {
    use ardent_core::config::Config;
    use ardent_core::properties::EditKind;
    let document = |order: [&str; 2]| {
        let mut doc = function_document(false);
        doc.tag_definitions = Config::from_yaml("schema: 1\ntag-definitions:\n  issue: {color: '#dddddd', properties: {priority: integer}}\n  urgent: {tags: [issue], color: '#ff0000'}\n  review: {tags: [issue], color: '#00ff00', properties: {priority: integer, reviewer: string}}").expect("tag definitions").tag_definitions;
        doc.tag_definitions
            .extend_format_metadata([("rust.fn".into(), FormatTag::default())].into());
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
            "actions",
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
        ["rust.fn", "true", "pub", "Loading…"]
    );
    for (name, value) in [
        ("tags", "#urgent #review"),
        ("", "#urgent"),
        ("", "#review"),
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
            properties: [(
                "priority".into(),
                MemberDefinition::Type(ValueType::Integer),
            )]
            .into_iter()
            .collect(),
            ..FormatTag::default()
        };
        let inheritor = FormatTag {
            tags: vec!["shared".into()],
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
        ("", "#urgent"),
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
    for (name, value) in [("tags", "#layout"), ("", "#layout")] {
        select(&mut page, name, value);
        page.navigate_property(Action::Unfold);
    }
    let mut doc = function_document(false);
    doc.tag_definitions
        .extend_format_metadata([("layout".into(), FormatTag::default())].into());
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
        "schema: 1\ntag-definitions:\n  helper: {color: '#123456', children: ['🍎, note', helper]}",
    )
    .map_err(io::Error::other)?
    .tag_definitions;
    doc.tag_definitions.extend_format_metadata(
        [(
            "rust.fn".into(),
            FormatTag {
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
        row.value_tag_colors(&page.document, value)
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
    assert!(
        children
            .value_tag_colors(&page.document, &children.property.value)
            .is_empty()
    );
    Ok(())
}

#[test]
fn action_tag_groups_top_level_fields_and_keeps_unfolded_declarations_together() -> io::Result<()> {
    let page = Page::new(function_document(false))?;
    let mut folds = Folds::default();
    folds.opened.insert(vec!["properties".into()]);
    let rows = page.fold_rows(
        PropertyList::Modal,
        Some(InspectionRows::Tag("action")),
        &folds,
    );
    assert_eq!(rows.first().and_then(|row| row.section.as_deref()), None);
    let mut section = "#root";
    for row in rows.iter().filter(|row| row.path.len() == 1) {
        if let Some(label) = row.section.as_deref() {
            section = label;
        }
        match row.property.name.as_str() {
            "final" => assert_eq!(section, "#tag"),
            "properties" | "actions" => assert_eq!(section, "#action"),
            "name" | "show-when-empty" => assert_eq!(section, "#root"),
            _ => {}
        }
    }
    let members: Vec<_> = rows
        .iter()
        .filter(|row| row.path.len() == 2 && row.path[0] == "properties")
        .collect();
    assert!(members.iter().all(|row| row.section.is_none()));
    for key in ["root.type", "action.arguments", "action.enabled"] {
        assert!(
            members
                .iter()
                .any(|row| row.declaration.as_deref() == Some(key))
        );
    }
    Ok(())
}

#[test]
fn inspecting_enabled_opens_its_declaration() -> io::Result<()> {
    use crate::instance_actions::InspectorAction;
    use ardent_core::actions::AvailableActions;
    let page = Page::new(function_document(false))?;
    let path = "sample.rs#outer";
    let offers = InspectorAction::explain(
        path,
        AvailableActions {
            delete: Some(path.into()),
            ..Default::default()
        },
    );
    let groups = actions::instances(
        ActionOwner::Instance {
            node: path.into(),
            tag: "root".into(),
        },
        offers.iter(),
        &page.document.tag_definitions,
    );
    let Contents::Action(_, fields) = &groups[0].3 else {
        return Err(io::Error::other("expected delete action"));
    };
    let inspected = InspectionRows::Action("@delete-node", fields);
    let folds = Folds::default();
    let rows = page.fold_rows(PropertyList::Modal, Some(inspected), &folds);
    assert!(
        rows.iter()
            .any(|row| row.section.as_deref() == Some("#action"))
    );
    assert!(rows.iter().all(|r| r.property.name != "offered"));
    let row = rows
        .iter()
        .find(|row| row.property.name == "enabled")
        .expect("action field");
    let info = page
        .selected_inspection(
            super::super::InspectionKind::Property,
            PropertyList::Modal,
            Some(inspected),
            row.root,
            &folds,
        )
        .expect("declaration viewer");
    assert_eq!(info.subject.title(), "action.enabled");
    let metadata = page.fold_rows(PropertyList::Modal, Some(info.source()), &folds);
    assert!(
        metadata
            .iter()
            .any(|r| r.declaration.as_deref() == Some("property.value-type")
                && r.property.name == "value-type"
                && r.property.value == "Boolean")
    );
    Ok(())
}

#[test]
fn the_tags_field_shows_prototypes_and_each_references_own_requirement() -> io::Result<()> {
    let mut doc = function_document(false);
    doc.tag_definitions = ardent_core::config::Config::from_yaml(
        "schema: 1\ntag-definitions:\n  base: {color: '#123456'}\n  owner: {color: '#123456', tags: [base, {tag: review, required: false}]}\n  review: {color: '#123456'}\n",
    ).map_err(io::Error::other)?.tag_definitions;
    let page = Page::new(doc)?;
    let mut folds = Folds::default();
    folds.opened.insert(vec!["root.tags".into()]);
    folds
        .opened
        .insert(vec!["root.tags".into(), "review".into()]);
    let rows = page.fold_rows(
        PropertyList::Modal,
        Some(InspectionRows::Tag("owner")),
        &folds,
    );
    let tags = rows
        .iter()
        .find(|row| row.path == ["root.tags"])
        .expect("tags row");
    assert_eq!(tags.declaration.as_deref(), Some("root.tags"));
    assert_eq!(tags.property.value, "#base #review");
    let required = rows
        .iter()
        .find(|row| row.path == ["root.tags", "review", "required"])
        .expect("reference setting");
    assert_eq!(required.property.value, "false");
    assert!(
        !rows
            .iter()
            .any(|row| row.property.name == "tag-applications")
    );
    Ok(())
}
