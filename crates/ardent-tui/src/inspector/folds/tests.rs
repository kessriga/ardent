use std::io;
use std::sync::Arc;

use ardent_core::outline::ScannedNode;
use ardent_core::tags::FormatTag;

use super::*;
use crate::tests::scanned_document;

#[test]
fn an_empty_provider_default_is_distinct_from_absence() -> io::Result<()> {
    let mut doc = crate::tests::editing_document("")?;
    let key = "review.code";
    let row = Row {
        property: Cow::Owned(property("default", String::new())),
        section: None,
        root: 0,
        path: vec![],
        declaration: Some("system.property.default".into()),
        node_property: None,
        structured_kind: None,
        contents: Contents::Definition(key.into(), DeclarationField::PropertyDefault),
        tag_leaf: false,
    };
    let mut definition = PropertyDefinition::new("example.Code", false);
    doc.property_definitions
        .insert(key.into(), definition.clone());
    assert!(!row.supplied_empty_string(&doc));
    definition.default = Some(tags::DeclarationValue::Text(String::new()));
    doc.property_definitions.insert(key.into(), definition);
    assert!(row.supplied_empty_string(&doc));
    Ok(())
}

#[test]
fn tag_and_local_strings_keep_absence_clear_and_empty_separate() -> io::Result<()> {
    let mut doc = crate::tests::editing_document("")?;
    let key = "review.code";
    doc.tag_definitions = ardent_core::config::Config::from_yaml(
        "schema: 1\ntag-definitions:\n  review:\n    properties: {code: string}\n    fields: {review.code: raw}\n",
    ).expect("tag").tag_definitions;
    let mut row = Row {
        property: Cow::Owned(property("code", String::new())),
        section: None,
        root: 0,
        path: vec![],
        declaration: Some(key.into()),
        node_property: None,
        structured_kind: None,
        contents: Contents::TagField("review".into(), tags::ValueType::String),
        tag_leaf: false,
    };
    for result in [None, Some(String::new())] {
        let supplied = result.is_some();
        doc.tag_results.entry("review".into()).or_default().insert(
            key.into(),
            tags::ResolvedProperty {
                calculation: None,
                read_contribution: false,
                local: None,
                effective: Ok(result.map(ardent_core::view::FieldValue::Text)),
            },
        );
        assert_eq!(row.supplied_empty_string(&doc), supplied);
    }
    let position = (1, 2);
    row.node_property = Some(position);
    row.contents = Contents::Scalar;
    doc.expressions
        .insert(position, PropertyExpression::Formula("this.value".into()));
    let mut page = Page::new(doc)?;
    for (state, label, supplied) in [
        (None, "value", false),
        (Some(None), "cleared value", false),
        (
            Some(Some(ardent_core::view::FieldValue::Text(String::new()))),
            "value",
            true,
        ),
    ] {
        if let Some(value) = state {
            page.document.local_values.insert(position, value);
        }
        let fields = row.inspection_fields(
            &page,
            key,
            page.document.definition(key).expect("definition"),
        );
        let field = |id: &str| fields.iter().find(|f| f.0 == id).expect("intrinsic");
        assert_eq!(field("system.property.formula").1.name, "inherited formula");
        let (_, value, _, contents) = field("system.property.value");
        assert_eq!(value.name, label);
        let local = Row {
            property: Cow::Borrowed(value),
            section: None,
            root: 0,
            path: vec![],
            declaration: None,
            node_property: None,
            structured_kind: None,
            contents: contents.clone(),
            tag_leaf: false,
        };
        assert_eq!(local.supplied_empty_string(&page.document), supplied);
    }
    Ok(())
}

#[test]
fn direct_tag_edits_index_the_authored_members_of_the_displayed_list() -> io::Result<()> {
    let mut doc = crate::tests::editing_document("#implied #review")?;
    doc.tag_definitions = ardent_core::config::Config::from_yaml(
        "schema: 1\ntag-definitions:\n  review: {color: '#112233'}\n",
    )
    .expect("project tag")
    .tag_definitions;
    let target = doc.edits.get_mut(&(1, 2)).expect("fixture row");
    target.field = "system.root.tags".into();
    target.kind = EditKind::AssignedTags {
        type_tag: doc.outline.nodes[1].type_tag.clone(),
        fingerprint: doc.outline.nodes[1].fingerprint.clone(),
        original: vec!["review".into()],
        tags: vec!["review".into()],
    };
    doc.declarations.insert((1, 2), "system.root.tags".into());
    doc.tags.insert(1, vec!["implied".into(), "review".into()]);
    let mut page = Page::new(doc)?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    unfold(&mut page, &["system.root.tags"]);
    for (tag, index) in [("implied", None), ("review", Some(0))] {
        focus(&mut page, &["system.root.tags", tag]);
        let current = page.cursor.as_ref().expect("viewer");
        let (owner, position) = page.list_row(current).expect("tag item");
        assert!(owner.is_some());
        assert_eq!(position, index);
    }
    unfold(&mut page, &["system.root.tags", "review"]);
    focus(
        &mut page,
        &["system.root.tags", "review", "system.root.name"],
    );
    let current = page.cursor.as_ref().expect("viewer");
    assert!(page.list_row(current).is_none());
    assert!(page.list_for_append(current).is_some());
    focus(
        &mut page,
        &["system.root.tags", "review", "system.root.tags"],
    );
    let current = page.cursor.as_ref().expect("viewer");
    assert!(
        matches!(page.list_for_append(current).map(|target| target.kind),
        Some(EditKind::AppendDeclaredTag { owner, original }) if owner == "review" && original.is_empty())
    );
    Ok(())
}

#[test]
fn restricted_local_list_shows_only_saved_items() -> io::Result<()> {
    use ardent_core::view::FieldValue;

    let key = "self:entry.haha";
    for (saved, expected) in [("", vec![]), ("[]", vec![]), (r#"["asdf"]"#, vec!["asdf"])] {
        let mut doc = crate::tests::editing_document(saved)?;
        doc.declarations.insert((1, 2), key.into());
        let mut definition = PropertyDefinition::new("List<String>", true);
        definition.choices.resolve(vec![
            FieldValue::Text("asdf".into()),
            FieldValue::Text("zcxv".into()),
        ]);
        doc.property_definitions.insert(key.into(), definition);
        let mut page = Page::new(doc)?;
        page.tree.navigate(Action::Next);
        page.show_properties();
        unfold(&mut page, &[key]);
        let visible = rows(&page);
        let values: Vec<_> = visible
            .iter()
            .filter(|row| row.path.len() == 2 && row.path[0] == key)
            .map(|row| row.property.value.as_str())
            .collect();
        assert_eq!(values, expected);
    }
    Ok(())
}

#[test]
fn union_item_edits_follow_local_positions_and_skip_inherited_only_items() -> io::Result<()> {
    let mut doc = crate::tests::editing_document(r#"["a","b","c"]"#)?;
    let target = doc.edits.get_mut(&(1, 2)).expect("fixture row");
    target.field = "review.labels".into();
    target.kind = EditKind::Tag {
        declaration: tags::ValueType::StringList,
        original: tags::ValueType::StringList
            .list_parse(r#"["b","c"]"#)
            .expect("list"),
    };
    doc.declarations.insert((1, 2), "review.labels".into());
    let mut definition = PropertyDefinition::new("List<String>", true);
    definition.formula = tags::FormulaSetting::Expression("union(this)".into());
    doc.property_definitions
        .insert("review.labels".into(), definition);
    let mut page = Page::new(doc)?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    unfold(&mut page, &["review.labels"]);
    for (item, expected) in [
        ("@item/0", None),
        ("@item/1", Some(0)),
        ("@item/2", Some(1)),
    ] {
        focus(&mut page, &["review.labels", item]);
        let cursor = page.cursor.as_ref().expect("viewer");
        let (target, index) = page.list_row(cursor).expect("list");
        assert!(target.is_some());
        assert_eq!(index, expected);
    }
    Ok(())
}

#[test]
fn list_selection_preserves_duplicate_positions_and_appends_after_existing_rows() -> io::Result<()>
{
    let text = r#"["a,b","a,b",""]"#;
    let mut doc = crate::tests::editing_document(text)?;
    let target = doc.edits.get_mut(&(1, 2)).expect("fixture row");
    target.field = "review.labels".into();
    target.kind = EditKind::UnsetTag {
        label_formula: None,
        type_tag: doc.outline.nodes[1].type_tag.clone(),
        declaration: tags::ValueType::StringList,
        fingerprint: doc.outline.nodes[1].fingerprint.clone(),
    };
    doc.declarations.insert((1, 2), "review.labels".into());
    doc.property_definitions.insert(
        "review.labels".into(),
        PropertyDefinition::new("List<String>", true),
    );
    let mut page = Page::new(doc)?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    unfold(&mut page, &["review.labels"]);
    focus(&mut page, &["review.labels", "@item/1"]);
    let mut cursor = page.cursor.take().expect("viewer");
    assert!(matches!(page.list_row(&cursor), Some((Some(_), Some(1)))));
    let old = cursor.folds.selected.clone();
    let parent = page
        .open_list_for_insert(&mut cursor)
        .expect("appendable header");
    assert_eq!(cursor.folds.selected, old);
    let mut rows = page.fold_rows(cursor.list, None, &cursor.folds);
    let index = append_list_draft_row(&mut rows, &parent).expect("draft row");
    assert_eq!(rows[index - 3].property.value, "a,b");
    assert_eq!(rows[index - 2].property.value, "a,b");
    assert_eq!(rows[index - 1].property.value, "\"\"");
    assert_eq!(
        rows[index].path.last().map(String::as_str),
        Some("@new-list-item")
    );
    Ok(())
}

#[test]
fn set_property_and_its_arguments_show_transitively_inherited_declarations() {
    let schema = ardent_core::config::Config::from_yaml(
        "schema: 1
tag-definitions:
  audit: {color: '#abcdef', properties: {note: string, actions: string}}
  reviewed: {color: '#123456', tags: [audit]}
tag-extensions:
  system.action: {tags: [{tag: reviewed, required: false}]}
  system.argument: {tags: [reviewed]}
  system.property: {tags: [reviewed]}",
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
    assert!(
        tag.iter()
            .any(|f| f.0 == "system.tag.actions" && f.2.as_deref() == Some("system.tag.actions"))
    );
    let tag_type = tag_fields(
        "system.tag",
        schema.inspect_tag("system.tag").expect("system.tag"),
        &schema,
    );
    assert!(
        tag_type
            .iter()
            .any(|f| f.2.as_deref() == Some("system.tag.final"))
    );
    let actions = actions::declarations(
        "system.tag",
        &schema
            .action_declarations("system.tag", &[])
            .expect("tag grants"),
        &schema,
    );
    let set = actions
        .iter()
        .find(|f| f.0 == "set-property")
        .expect("set property");
    let Contents::Action(_, fields, _) = &set.3 else {
        unreachable!()
    };
    let assert_fields = |fields: &[Field]| {
        for (key, value) in [("system.tag.final", "false"), ("audit.note", "")] {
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
        .find(|f| f.2.as_deref() == Some("system.action.arguments"))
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
            .any(|f| f.2.as_deref() == Some("system.root.tags") && f.1.value == "#reviewed")
    );
    let fields = property_fields(
        schema
            .property_definition("system.action.enabled")
            .expect("enabled"),
        "system.action.enabled",
        &schema,
        None,
    );
    assert_fields(&fields);
    assert!(fields.iter().all(|field| field.1.name != "target-tag"));
    assert!(
        fields
            .iter()
            .any(|field| field.0 == "system.property.formula" && field.1.value == "replace(this)")
    );
    assert!(
        fields
            .iter()
            .all(|field| field.0 != "system.property.template")
    );
}

#[test]
fn the_same_property_on_two_nodes_keeps_both_targets_and_their_states() {
    use crate::instance_actions::InspectorAction;
    use ardent_core::actions::{AvailableActions, PropertyAction};

    let paths = ["notes.md", "notes.md#Task"];
    let mut offered = InspectorAction::explain(
        paths[0],
        AvailableActions {
            set_property: paths
                .map(|path| PropertyAction {
                    node_path: path.into(),
                    declaration: "demo.deadline".into(),
                    property: "deadline".into(),
                    constraint: "date".into(),
                })
                .into(),
            ..Default::default()
        },
    );
    offered[1].enabled = false;
    let rows = actions::instances(
        ActionOwner::Instance {
            prototypes: Vec::new(),
            node: paths[0].into(),
            tag: "demo.task".into(),
        },
        offered.iter(),
        &[],
        &TagDefinitions::default(),
    );
    let Contents::Action(_, fields, _) = &rows[0].3 else {
        unreachable!()
    };
    fn children<'a>(rows: &'a [Field], key: &str) -> &'a [Field] {
        let field = rows.iter().find(|f| f.0 == key).expect("list");
        let Contents::Fields(items) = &field.3 else {
            unreachable!()
        };
        items
    }
    let arguments = children(fields, "system.action.arguments");
    let Contents::Argument(_, selector) = &arguments[0].3 else {
        unreachable!()
    };
    let choices = children(selector, "system.argument.allowed-values");
    assert_eq!(choices.len(), 2);
    for (choice, path) in choices.iter().zip(paths) {
        let Contents::Fields(details) = &choice.3 else {
            unreachable!()
        };
        assert!(
            details
                .iter()
                .any(|f| f.0 == "node-path" && f.1.value == path)
        );
        assert!(
            details
                .iter()
                .any(|f| f.0 == "enabled" && f.1.value == (path == paths[0]).to_string())
        );
    }
}

#[test]
fn unavailable_workspace_actions_keep_their_signature_and_prototype() -> Result<(), String> {
    use crate::instance_actions::InspectorAction;
    use ardent_core::actions::{ActionId, ActionParameter, AvailableActions, WorkspaceActionOffer};

    let mut definitions = TagDefinitions::default();
    let action = FormatTag {
        type_tag: Some("system.action".into()),
        is_node: false,
        description: Some("Rename the selected item.".into()),
        ..Default::default()
    };
    definitions.resolve_formats([("demo.rename".into(), action)].into(), Default::default())?;
    let offered = InspectorAction::explain(
        "a.rs",
        AvailableActions {
            workspace: vec![WorkspaceActionOffer {
                destination_effects: Default::default(),
                id: ActionId::Workspace("demo.rename".into()),
                node_path: "a.rs".into(),
                granted_by: vec!["demo.file".into()],
                arguments: vec![ActionParameter::required("new-name", None)],
                result: String::new(),
                enabled: false,
            }],
            ..Default::default()
        },
    );
    let rows = actions::instances(
        ActionOwner::Instance {
            prototypes: Vec::new(),
            node: "a.rs".into(),
            tag: "demo.file".into(),
        },
        offered.iter(),
        &[],
        &definitions,
    );
    let Contents::Action(_, fields, summary) = &rows[0].3 else {
        unreachable!()
    };
    assert_eq!(summary, "Rename the selected item.");
    for (key, value) in [
        ("system.root.base", "demo.rename"),
        ("system.root.description", ""),
        ("system.action.arguments", "new-name"),
        ("system.action.enabled", "false"),
    ] {
        assert!(
            fields.iter().any(|f| f.0 == key && f.1.value == value),
            "{key}"
        );
    }
    assert!(!offered[0].can_change_enabled);
    Ok(())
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
            prototypes: Vec::new(),
            node: target.into(),
            tag: "system.root".into(),
        },
        offered.iter(),
        &[],
        &TagDefinitions::default(),
    );
    let Contents::Action(_, fields, _) = &rows[0].3 else {
        unreachable!()
    };
    let field = |key| fields.iter().find(|f| f.0 == key).expect("action field");
    assert!(fields.iter().all(|f| f.0 != "offered"));
    let Contents::Fields(inputs) = &field("system.action.arguments").3 else {
        unreachable!()
    };
    let Contents::Argument(_, direction) = &inputs[0].3 else {
        unreachable!()
    };
    assert!(
        direction
            .iter()
            .any(|f| f.0 == "system.argument.allowed-values" && f.1.value == "before, after")
    );
    let Contents::Argument(_, sibling) = &inputs[1].3 else {
        unreachable!()
    };
    assert!(
        sibling
            .iter()
            .any(|f| f.0 == "system.argument.type" && f.1.value == "NodePath")
    );
    assert!(
        sibling
            .iter()
            .any(|f| f.0 == "system.argument.required" && f.1.value == "true")
    );
    assert!(
        sibling
            .iter()
            .any(|f| f.0 == "system.argument.allowed-values" && f.1.value.is_empty())
    );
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
        prototypes: Vec::new(),
        node: path.into(),
        tag: "system.root".into(),
    };
    let actions = actions::instances(
        owner.clone(),
        offers.iter(),
        &[],
        &TagDefinitions::default(),
    );
    let Contents::Action(_, fields, _) = &actions[0].3 else {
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
            title: "@delete-node".into(),
            subject: InspectionSubject::Action {
                label: "@delete-node".into(),
                key: "delete-node".into(),
                owner,
            },
            origin: InspectionOrigin::Fold(Vec::new()),
            node_property: None,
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
        row.contains("markdown/shift-log.md#") && row.contains("..."),
        "{row}"
    );
    assert!(!compact.contains("item.3"));
    browser.key(Char('l'), 12, false, &load);
    let page = snapshot(&browser, 66, 28).1;
    assert!(page.more);
    browser.key(
        crossterm::event::KeyCode::PageDown,
        page.page_height,
        page.more,
        &load,
    );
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
            prototypes: Vec::new(),
            node: target.into(),
            tag: "system.root".into(),
        },
        offered.iter(),
        &[],
        &TagDefinitions::default(),
    );
    let Contents::Action(_, fields, summary) = &rows[0].3 else {
        unreachable!()
    };
    let value = |name: &str| {
        fields
            .iter()
            .find(|f| f.0 == name)
            .map(|f| f.1.value.as_str())
    };
    assert_eq!(
        summary,
        "Deletes the node and its descendants from the source file."
    );
    assert_eq!(value("system.root.description"), Some(summary.as_str()));
    assert_eq!(value("system.action.arguments"), Some(""));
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
        .find(|(id, ..)| id == "system.node.edit-action")
        .expect("primary edit");
    assert_eq!(edit.value, "@set-property param.name");
}

#[test]
fn structural_create_choices_match_plugin_grants_and_can_be_empty() {
    use ardent_core::actions::CreateGrant;
    let mut definitions = TagDefinitions::default();
    definitions.extend_format_metadata(
        [
            (
                "rust.struct".into(),
                FormatTag {
                    actions: vec![CreateGrant::new("rust.field".into())],
                    ..Default::default()
                },
            ),
            ("rust.field".into(), FormatTag::default()),
            ("markdown.heading".into(), FormatTag::default()),
        ]
        .into(),
    );
    for (id, targets) in [
        ("rust.struct", &["rust.field"][..]),
        ("rust.field", &[]),
        ("markdown.heading", &[]),
    ] {
        let tag = definitions.inspect_tag(id).expect("format tag");
        let fields = tag_fields(id, tag, &definitions);
        let actions = fields
            .iter()
            .find(|f| f.0 == "system.tag.actions")
            .expect("actions");
        let Contents::Fields(groups) = &actions.3 else {
            unreachable!()
        };
        let create = groups
            .iter()
            .find(|f| f.0 == "create-node")
            .expect("create-node");
        let Contents::Action(_, properties, _) = &create.3 else {
            unreachable!()
        };
        let inputs = properties
            .iter()
            .find(|f| f.0 == "system.action.arguments")
            .expect("arguments");
        let Contents::Fields(entries) = &inputs.3 else {
            unreachable!()
        };
        let Contents::Argument(_, selector) = &entries[0].3 else {
            unreachable!()
        };
        let allowed = selector
            .iter()
            .find(|f| f.0 == "system.argument.allowed-values")
            .expect("allowed types");
        match &allowed.3 {
            Contents::Fields(choices) => {
                let keys: Vec<_> = choices.iter().map(|f| f.0.as_str()).collect();
                assert_eq!(keys, targets, "{id}");
            }
            Contents::Scalar => assert!(targets.is_empty() && allowed.1.value.is_empty(), "{id}"),
            _ => unreachable!(),
        }
    }
}

#[test]
fn action_catalogs_follow_tag_and_node_while_root_only_supplies_a_name_grant() -> io::Result<()> {
    let page = Page::new(function_document(false))?;
    let definitions = &page.document.tag_definitions;
    let grants = definitions
        .action_declarations("system.root", &[])
        .expect("root grants");
    assert!(
        grants
            .iter()
            .any(|a| a.verb == ardent_core::tags::ActionVerb::SetProperty
                && a.target == "system.root.name")
    );
    for (tag, expected) in [
        ("system.root", &[][..]),
        ("system.tag", &["@add-property", "@set-property"][..]),
        (
            "system.node",
            &[
                "@add-property",
                "@create-node",
                "@delete-node",
                "@move-node",
                "@set-property",
            ][..],
        ),
    ] {
        let mut folds = Folds::default();
        folds.opened.insert(vec!["system.tag.actions".into()]);
        let rows = page.fold_rows(PropertyList::Modal, Some(InspectionRows::Tag(tag)), &folds);
        assert_eq!(
            rows.iter()
                .any(|r| r.declaration.as_deref() == Some("system.tag.actions")),
            tag != "system.root"
        );
        let mut verbs: Vec<_> = rows
            .iter()
            .filter(|r| r.path.len() == 2 && r.path[0] == "system.tag.actions")
            .map(|r| r.property.value.as_str())
            .collect();
        verbs.sort_unstable();
        assert_eq!(verbs, expected, "#{tag}");
    }
    Ok(())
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
        scanned("fn", "ordinary", vec![]),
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
            (
                "rust.base".into(),
                schema(&["rust.intermediate"], &["where"]),
            ),
            ("rust.intermediate".into(), schema(&[], &[])),
            ("rust.fn".into(), schema(&["rust.base"], &["helper"])),
            ("rust.where".into(), schema(&[], &[])),
            ("layout".into(), schema(&["rust.base"], &["note"])),
            ("review".into(), schema(&[], &["helper"])),
        ]
        .into(),
    );
    if !show_where {
        doc.hidden_empty_nodes.insert(2);
    }
    for (node, rows) in [
        (
            1,
            vec![
                ("system.root.base", "rust.fn"),
                ("system.root.tags", "#layout"),
            ],
        ),
        (
            2,
            vec![
                ("system.root.base", "rust.where"),
                ("system.root.tags", "#review"),
                (
                    "system.root.show-when-empty",
                    if show_where { "true" } else { "false" },
                ),
                ("legacy.owner", "Ada"),
            ],
        ),
        (
            3,
            vec![
                ("system.root.base", "rust.fn"),
                ("system.root.description", "first helper"),
            ],
        ),
        (
            4,
            vec![
                ("system.root.base", "rust.fn"),
                ("system.root.description", "second helper"),
            ],
        ),
        (
            5,
            vec![
                ("system.root.base", "system.root"),
                ("system.root.tags", "#review"),
                ("system.root.show-when-empty", "true"),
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
    doc.tags.insert(1, vec!["layout".into()]);
    doc.tags.insert(5, vec!["review".into()]);
    doc.tags.insert(2, vec!["review".into()]);
    doc
}

fn rows(page: &Page) -> Vec<Row<'_>> {
    let cursor = page.cursor.as_ref().expect("properties open");
    page.fold_rows(cursor.list, None, &cursor.folds)
}

fn focus(page: &mut Page, path: &[&str]) {
    let visible = rows(page);
    let cursor = page.cursor.as_ref().expect("open viewer");
    let current = cursor.folds.position(&visible, cursor.row);
    let target = visible
        .iter()
        .position(|row| row.path == path)
        .expect("visible row");
    let direction = if current < target {
        Action::Next
    } else {
        Action::Previous
    };
    for _ in 0..current.abs_diff(target) {
        page.navigate_property(direction);
    }
}
fn unfold(page: &mut Page, path: &[&str]) {
    focus(page, path);
    page.navigate_property(Action::Unfold);
}

fn function_view(show_where: bool) -> io::Result<Page> {
    let mut page = Page::new(function_document(show_where))?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    Ok(page)
}

#[test]
fn indirect_tags_stay_with_the_direct_route_and_tag_folds_match_tag_inspection() -> io::Result<()> {
    let mut page = function_view(false)?;
    let visible = rows(&page);
    assert!(!visible.iter().any(|row| matches!(
        row.section.as_deref(),
        Some("#rust.base" | "#rust.intermediate" | "#system.tag")
    )));
    let children: Vec<_> = visible
        .iter()
        .filter(|row| row.property.name == "children")
        .map(row_signature)
        .collect();
    assert_eq!(
        children,
        [
            (
                "@children/rust.fn".into(),
                "where, helper.1, helper.2".into(),
                None
            ),
            ("@children/layout".into(), "note".into(), None),
        ]
    );
    for (prefix, id) in [
        (vec!["system.root.base"], "rust.fn"),
        (vec!["system.root.tags", "layout"], "layout"),
    ] {
        if prefix.len() == 2 {
            unfold(&mut page, &["system.root.tags"]);
        }
        unfold(&mut page, &prefix);
        let cursor = page.cursor.as_ref().expect("tag cursor");
        let target = page
            .selected_inspection(
                super::super::InspectionKind::Tag,
                PropertyList::Modal,
                None,
                cursor.row,
                &cursor.folds,
            )
            .expect("tag inspection");
        assert_eq!(target.title, id);
        let direct: Vec<_> = page
            .fold_rows(
                PropertyList::Modal,
                Some(target.source()),
                &Folds::default(),
            )
            .iter()
            .map(row_signature)
            .collect();
        let nested: Vec<_> = rows(&page)
            .iter()
            .filter(|row| row.path.len() == prefix.len() + 1 && row.path[..prefix.len()] == prefix)
            .map(row_signature)
            .collect();
        if id == "rust.fn" {
            assert!(
                direct
                    .iter()
                    .any(|(_, _, section)| section.as_deref() == Some("#rust.base"))
            );
            assert!(
                !direct
                    .iter()
                    .any(|(_, _, section)| section.as_deref() == Some("#rust.intermediate"))
            );
        }
        assert_eq!(
            nested,
            direct
                .into_iter()
                .filter(|(_, _, heading)| heading.is_none())
                .collect::<Vec<_>>()
        );
    }
    Ok(())
}

#[test]
fn navigation_selects_empty_and_adjacent_direct_tag_headings_in_both_directions() -> io::Result<()>
{
    let mut doc = function_document(false);
    doc.tag_definitions.extend_format_metadata(
        [(
            "empty".into(),
            FormatTag {
                is_node: false,
                ..Default::default()
            },
        )]
        .into(),
    );
    doc.tags
        .get_mut(&1)
        .expect("assigned tags")
        .insert(0, "empty".into());
    Arc::make_mut(&mut doc.properties)
        .get_mut(&1)
        .expect("node properties")[1]
        .value = "#empty #layout".into();
    let mut page = Page::new(doc)?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    let visible = rows(&page);
    let at = visible
        .iter()
        .position(|row| row.section.as_deref() == Some("#empty"))
        .expect("direct tag heading");
    assert_eq!(visible[at + 1].section.as_deref(), Some("#layout"));
    focus(&mut page, &["@group/#empty"]);
    page.navigate_property(Action::Next);
    assert_eq!(
        page.cursor.as_ref().expect("viewer").folds.selected,
        ["@group/#layout"]
    );
    page.navigate_property(Action::Previous);
    assert_eq!(
        page.cursor.as_ref().expect("viewer").folds.selected,
        ["@group/#empty"]
    );
    Ok(())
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
    let load = |_: &str| {
        let mut doc = function_document(false);
        doc.tag_definitions = Config::from_yaml(
            "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  layout: {color: '#123456', actions: [[create-node, rust.fn]]}",
        ).expect("project tag").tag_definitions;
        doc.tag_definitions.extend_format_metadata(
            [
                (
                    "rust.fn".into(),
                    FormatTag {
                        children: vec!["where".into()],
                        ..FormatTag::default()
                    },
                ),
                ("rust.where".into(), FormatTag::default()),
            ]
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
    unfold(subject, &["system.root.base"]);
    unfold(subject, &["system.root.tags"]);
    unfold(subject, &["system.root.tags", "layout"]);
    for (prefix, section, action, grantor) in [
        (
            vec!["system.root.base"],
            "@actions/rust.fn",
            "set-property",
            "system.root",
        ),
        (
            vec!["system.root.tags", "layout"],
            "@actions/layout",
            "create-node",
            "layout",
        ),
    ] {
        for mut path in [prefix, vec![]] {
            path.push(if path.is_empty() {
                section
            } else {
                "system.tag.actions"
            });
            let mut item_path = path.clone();
            item_path.push(action);
            assert!(!rows(subject).iter().any(|row| row.path == item_path));
            unfold(subject, &path);
            path.push(action);
            unfold(subject, &path);
            path.push("system.action.granted-by");
            let visible = rows(subject);
            let row = visible
                .iter()
                .find(|row| row.path == path)
                .expect("grantor row");
            assert_eq!(row.property.value, grantor);
        }
    }
    let child = subject.document.outline.nodes[2].path.clone();
    let mut child_path = vec!["@children/rust.fn"];
    unfold(subject, &child_path);
    child_path.push(&child);
    unfold(subject, &child_path);
    assert!(browser.poll_instance_actions());
    child_path.push("@actions/rust.where");
    unfold(page(&mut browser), &child_path);
    child_path.push("set-property");
    unfold(page(&mut browser), &child_path);
    for name in ["system.action.arguments", "property"] {
        child_path.push(name);
        unfold(page(&mut browser), &child_path);
    }
    child_path.push("system.argument.allowed-values");
    unfold(page(&mut browser), &child_path);
    let child_name = format!("system.root.name on {child}");
    child_path.push(&child_name);
    unfold(page(&mut browser), &child_path);
    child_path.push("enabled");
    focus(page(&mut browser), &child_path);
    assert!(
        rows(page(&mut browser))
            .iter()
            .all(|row| row.path.len() == 1 || row.section.is_none())
    );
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
fn structural_leaf_keeps_its_empty_children_declaration() -> io::Result<()> {
    let mut doc = function_document(true);
    doc.tags.remove(&2);
    let mut page = Page::new(doc)?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    let child = page.document.outline.nodes[2].path.clone();
    unfold(&mut page, &["@children/rust.fn"]);
    unfold(&mut page, &["@children/rust.fn", &child]);
    let visible = rows(&page);
    let children = visible
        .iter()
        .find(|row| row.path == ["@children/rust.fn", child.as_str(), "@children/rust.where"])
        .expect("leaf inherits the fixed-children declaration");
    assert_eq!(children.declaration.as_deref(), Some("system.tag.children"));
    assert!(children.property.value.is_empty());
    assert!(!children.expandable());
    Ok(())
}

#[test]
fn inspecting_a_hidden_child_retains_its_own_values_and_type_on_refresh() -> io::Result<()> {
    let mut page = function_view(false)?;
    let parent = page.tree.selected;
    let child = page.document.outline.nodes[2].path.clone();
    unfold(&mut page, &["@children/rust.fn"]);
    focus(&mut page, &["@children/rust.fn", &child]);
    page.show_properties();
    let mut refreshed = Page::new(function_document(true))?;
    refreshed.restore(page);
    let cursor = refreshed.cursor.as_ref().expect("viewer");
    let entry = cursor.inspections.last().expect("child inspector");
    assert_eq!(entry.node_path(), Some(child.as_str()));
    assert_eq!(refreshed.tree.selected, parent);
    let rows = refreshed.fold_rows(cursor.list, Some(entry.source()), &entry.folds);
    let value = |key| {
        rows.iter()
            .find(|row| row.declaration.as_deref() == Some(key))
            .map(|row| row.property.value.as_str())
    };
    assert_eq!(value("system.root.base"), Some("rust.where"));
    assert_eq!(value("system.root.show-when-empty"), Some("true"));
    Ok(())
}

#[test]
fn t_follows_the_type_of_actions_arguments_and_concrete_children() -> io::Result<()> {
    let mut page = function_view(false)?;
    unfold(&mut page, &["@children/rust.fn"]);
    let child = page.document.outline.nodes[2].path.clone();
    focus(&mut page, &["@children/rust.fn", &child]);
    page.show_tag();
    let cursor = page.cursor.as_mut().expect("viewer");
    assert_eq!(
        cursor.inspections.pop().expect("child type").title,
        "rust.where"
    );

    let tag = InspectionRows::Tag("rust.fn");
    let mut folds = Folds::default();
    let action_path = ["system.tag.actions", "set-property"];
    for (path, expected) in [
        (action_path.as_slice(), "system.action"),
        (
            [
                "system.tag.actions",
                "set-property",
                "system.action.arguments",
                "property",
            ]
            .as_slice(),
            "system.argument",
        ),
    ] {
        folds.selected = path.iter().map(|id| (*id).into()).collect();
        for end in 1..path.len() {
            folds.opened.insert(folds.selected[..end].to_vec());
        }
        let inspected = page
            .selected_inspection(
                super::super::InspectionKind::Tag,
                PropertyList::Modal,
                Some(tag),
                0,
                &folds,
            )
            .expect("tag inspection");
        assert_eq!(inspected.title, expected);
    }
    Ok(())
}

#[test]
fn hidden_child_uses_its_own_type_tags_visibility_and_declarations() -> io::Result<()> {
    let mut page = function_view(false)?;
    page.tree.navigate(Action::Unfold);
    assert!(!page.tree.visible().any(|i| i == 2));
    let child = page.document.outline.nodes[2].path.clone();
    unfold(&mut page, &["@children/rust.fn"]);
    unfold(&mut page, &["@children/rust.fn", &child]);
    focus(
        &mut page,
        &["@children/rust.fn", &child, "system.root.show-when-empty"],
    );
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
            .map(|e| e.title.as_str()),
        Some("system.root.show-when-empty")
    );
    refreshed.cursor.as_mut().expect("cursor").inspections.pop();
    focus(
        &mut refreshed,
        &["@children/rust.fn", &child, "legacy.owner"],
    );
    refreshed.show_properties();
    assert_eq!(
        refreshed
            .cursor
            .as_ref()
            .and_then(|c| c.inspections.last())
            .map(|e| e.title.as_str()),
        Some("legacy.owner")
    );
    Ok(())
}

#[test]
fn a_fixed_child_has_the_same_rows_inline_and_standalone() -> io::Result<()> {
    let mut page = function_view(true)?;
    let child = page.document.outline.nodes[2].path.clone();
    let prefix = ["@children/rust.fn", child.as_str()];
    unfold(&mut page, &prefix[..1]);
    unfold(&mut page, &prefix);
    let nested: Vec<_> = rows(&page)
        .iter()
        .filter(|row| row.path.len() == 3 && row.path[..2] == prefix)
        .map(row_signature)
        .collect();
    focus(
        &mut page,
        &["@children/rust.fn", child.as_str(), "legacy.owner"],
    );
    page.navigate_property(Action::ToggleGroup);
    assert_eq!(
        page.cursor.as_ref().expect("viewer").folds.selected,
        ["@group/#rust.fn"]
    );
    assert!(
        !rows(&page)
            .iter()
            .any(|r| r.path.starts_with(&prefix.map(String::from)))
    );
    page.navigate_property(Action::ToggleGroup);
    assert_eq!(
        page.cursor.as_ref().expect("viewer").folds.selected,
        ["@group/#rust.fn"]
    );
    assert!(
        rows(&page)
            .iter()
            .any(|r| r.path == ["@children/rust.fn", child.as_str(), "legacy.owner"])
    );
    page.tree.navigate(Action::Unfold);
    page.tree.navigate(Action::Next);
    assert_eq!(page.tree.selected, 2);
    let direct: Vec<_> = rows(&page)
        .iter()
        .filter(|row| row.section.is_none())
        .map(row_signature)
        .collect();
    assert_eq!(nested, direct);
    assert!(nested.iter().any(|(path, _, _)| path == "legacy.owner"));
    Ok(())
}

fn row_signature(row: &Row<'_>) -> (String, String, Option<String>) {
    (
        row.path.last().expect("row identity").clone(),
        row.property.value.clone(),
        row.section.clone(),
    )
}

#[test]
fn repeated_fixed_children_keep_their_own_values_and_omit_outline_only_siblings() -> io::Result<()>
{
    let mut page = function_view(false)?;
    unfold(&mut page, &["@children/rust.fn"]);
    let visible = rows(&page);
    let type_children: Vec<_> = visible
        .iter()
        .filter(|row| row.path.len() == 2 && row.path[0] == "@children/rust.fn")
        .map(|row| row.property.value.as_str())
        .collect();
    assert_eq!(type_children, ["where", "helper.1", "helper.2"]);
    assert!(
        !visible
            .iter()
            .any(|row| row.property.value.contains("ordinary"))
    );
    for (index, description) in [(3, "first helper"), (4, "second helper")] {
        let path = page.document.outline.nodes[index].path.clone();
        unfold(&mut page, &["@children/rust.fn", &path]);
        let visible = rows(&page);
        let row = visible
            .iter()
            .find(|row| row.path == ["@children/rust.fn", &path, "system.root.description"])
            .expect("helper description");
        assert_eq!(row.property.value, description);
        assert_eq!(row.node_property, Some((index, 1)));
    }
    Ok(())
}

#[test]
fn assigned_tag_children_follow_the_node_that_carries_the_tag() -> io::Result<()> {
    let mut page = function_view(false)?;
    let child = page.document.outline.nodes[5].path.clone();
    unfold(&mut page, &["@children/layout"]);
    unfold(&mut page, &["@children/layout", &child]);
    let visible = rows(&page);
    let empty = visible
        .iter()
        .find(|row| row.path == ["@children/layout", &child, "@children/review"])
        .expect("note's assigned review tag declares helper children");
    assert!(empty.property.value.is_empty());
    assert!(!empty.expandable());
    Ok(())
}

#[test]
fn the_node_owns_its_local_fields() -> io::Result<()> {
    let mut doc = function_document(false);
    let properties = Arc::make_mut(&mut doc.properties)
        .get_mut(&1)
        .expect("function");
    let index = properties.len();
    properties.push(property("memo", "a local value".into()));
    properties.push(property("deadline", "Friday".into()));
    doc.declarations.insert(
        (1, index + 1),
        format!("@node/{}.deadline", doc.outline.nodes[1].path),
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
            .any(|row| row.path == ["@children/rust.fn"])
    );
    assert_eq!(
        visible[own + 1..]
            .iter()
            .map(|row| row.property.name.as_str())
            .collect::<Vec<_>>(),
        ["memo", "deadline"]
    );
    assert!(visible[own + 1].section.is_none());
    Ok(())
}

#[test]
fn a_node_named_like_a_view_section_folds_independently_after_a_rename() -> io::Result<()> {
    let node = |label: &str| -> io::Result<Page> {
        let mut doc = function_document(false);
        doc.outline.nodes[1].label = label.into();
        let fields = Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("function");
        for (key, name, value) in [
            ("@view.rust.schedule.deadline", "deadline", "Friday"),
            ("@node/sample.rs#outer.memo", "memo", "a local value"),
        ] {
            doc.declarations.insert((1, fields.len()), key.into());
            fields.push(property(name, value.into()));
        }
        let mut page = Page::new(doc)?;
        page.tree.navigate(Action::Next);
        Ok(page)
    };
    let mut before = node("View schedule")?;
    before.show_properties();
    focus(&mut before, &["@node/sample.rs#outer.memo"]);
    before.navigate_property(Action::ToggleGroup);

    let assert_folded = |page: &Page, label: &str| {
        let cursor = page.cursor.as_ref().expect("viewer");
        let visible = rows(page);
        let selected = &visible[cursor.folds.position(&visible, cursor.row)];
        assert_eq!(selected.path, ["@group/entity"]);
        assert!(cursor.folds.group_folded(&selected.path));
        assert!(
            selected
                .section
                .as_deref()
                .is_some_and(|text| text.starts_with(label))
        );
        assert!(visible.iter().any(|r| r.property.value == "Friday"));
        assert!(!visible.iter().any(|r| r.property.value == "a local value"));
    };
    assert_folded(&before, "View schedule");
    let mut renamed = node("Renamed")?;
    renamed.restore_cursor(&mut before);
    assert_folded(&renamed, "Renamed");
    renamed.navigate_property(Action::ToggleGroups);
    let remaining: Vec<_> = rows(&renamed)
        .iter()
        .filter(|row| row.section.is_none())
        .map(|row| row.path.clone())
        .collect();
    assert_eq!(
        remaining,
        [
            vec!["system.root.base".to_owned()],
            vec!["system.root.tags".to_owned()]
        ]
    );
    renamed.navigate_property(Action::ToggleGroups);
    assert!(
        rows(&renamed)
            .iter()
            .any(|row| row.property.value == "a local value")
    );
    assert!(
        rows(&renamed)
            .iter()
            .any(|row| row.property.value == "Friday")
    );
    Ok(())
}

#[test]
fn expanding_a_rust_module_type_keeps_all_nested_rows_under_the_open_top_group() -> io::Result<()> {
    let mut doc = function_document(false);
    doc.outline.nodes[1].type_tag = "rust.mod".into();
    Arc::make_mut(&mut doc.properties)
        .get_mut(&1)
        .expect("module fields")[0]
        .value = "rust.mod".into();
    doc.tag_definitions
        .extend_format_metadata([("rust.mod".into(), FormatTag::default())].into());
    let mut page = Page::new(doc)?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    unfold(&mut page, &["system.root.base"]);
    unfold(&mut page, &["system.root.base", "system.root.base"]);
    focus(&mut page, &["system.root.base", "system.tag.final"]);
    let visible = rows(&page);
    assert!(visible.iter().any(|r| r.path
        == ["system.root.base", "system.root.base", "system.root.name"]
        && r.property.value == "system.node"));
    assert!(
        visible
            .iter()
            .any(|r| r.section.as_deref() == Some("#rust.mod"))
    );
    assert!(
        visible
            .iter()
            .all(|r| r.path.len() == 1 || r.section.is_none())
    );
    let before: Vec<_> = visible.iter().map(row_signature).collect();
    page.navigate_property(Action::ToggleGroup);
    assert_eq!(
        page.cursor.as_ref().expect("viewer").folds.selected,
        ["system.root.base", "system.tag.final"]
    );
    assert_eq!(
        rows(&page).iter().map(row_signature).collect::<Vec<_>>(),
        before
    );
    Ok(())
}

#[test]
fn a_recursive_create_choice_keeps_reference_details_without_an_expansion_arrow() -> io::Result<()>
{
    use ardent_core::actions::CreateGrant;

    let mut doc = function_document(false);
    doc.tag_definitions.extend_format_metadata(
        [(
            "rust.mod".into(),
            FormatTag {
                actions: vec![CreateGrant::new("rust.mod".into())],
                ..Default::default()
            },
        )]
        .into(),
    );
    let page = Page::new(doc)?;
    let inspection = InspectionRows::Tag("rust.mod");
    let path: Vec<String> = [
        "system.tag.actions",
        "create-node",
        "system.action.arguments",
        "child-type",
        "system.argument.allowed-values",
        "rust.mod",
    ]
    .map(String::from)
    .into();
    let mut folds = Folds::default();
    for len in 1..path.len() {
        folds.opened.insert(path[..len].to_vec());
    }
    let visible = page.fold_rows(PropertyList::Modal, Some(inspection), &folds);
    let choice = visible
        .iter()
        .find(|row| row.path == path)
        .expect("recursive create choice");
    assert!(!choice.expandable());
    assert!(choice.prefix(&folds).ends_with("⚬ "));
    folds.selected = path;
    let reference = page
        .selected_inspection(
            super::super::InspectionKind::Property,
            PropertyList::Modal,
            Some(inspection),
            choice.root,
            &folds,
        )
        .expect("p opens the create choice details");
    let details = page.fold_rows(
        PropertyList::Modal,
        Some(reference.source()),
        &Folds::default(),
    );
    assert!(details.iter().any(
        |r| r.declaration.as_deref() == Some("system.action.granted-by")
            && r.property.value == "rust.mod"
    ));
    Ok(())
}

#[test]
fn later_or_unresolved_branches_preserve_the_first_route() -> io::Result<()> {
    use ardent_core::config::Config;
    let schema = Config::browse_settings(
        "schema: 1
formats: {demo: {}}
tag-definitions:
  issue: {properties: {priority: integer}}
  urgent: {tags: [issue]}
  pending: {tags: [demo.missing]}
  other: {tags: [{tag: pending, required: false}]}",
    )
    .expect("tag definitions")
    .tag_definitions;
    for tags in [
        &["urgent", "issue"][..],
        &["issue", "urgent"],
        &["urgent", "other"],
        &["urgent", "other", "issue"],
    ] {
        let mut doc = function_document(false);
        doc.tag_definitions = schema.clone();
        doc.tags
            .insert(1, tags.iter().copied().map(String::from).collect());
        let fields = Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("function");
        doc.declarations
            .insert((1, fields.len()), "issue.priority".into());
        fields.push(property("priority", "3".into()));
        let mut page = Page::new(doc)?;
        page.tree.navigate(Action::Next);
        page.show_properties();
        let visible = rows(&page);
        let priority = visible
            .iter()
            .position(|row| row.declaration.as_deref() == Some("issue.priority"))
            .expect("priority");
        let group = visible[..priority]
            .iter()
            .rev()
            .find_map(|row| row.section.as_deref());
        assert_eq!(group, Some(format!("#{}", tags[0]).as_str()));
    }
    Ok(())
}

#[test]
fn repeated_view_fields_keep_their_own_edit_targets() -> io::Result<()> {
    use ardent_core::properties::EditKind;
    let mut doc = function_document(false);
    let fields = Arc::make_mut(&mut doc.properties)
        .get_mut(&1)
        .expect("function");
    for (entry, value) in [("first", "Friday"), ("second", "Monday")] {
        let at = (1, fields.len());
        fields.push(property("deadline", value.into()));
        doc.declarations
            .insert(at, "@view.rust.schedule.deadline".into());
        doc.edits.insert(
            at,
            EditTarget {
                kind: EditKind::Stored,
                file: "sample.rs".into(),
                node: doc.outline.nodes[1].path.clone(),
                plugin: "schedule".into(),
                entry: entry.into(),
                field: "deadline".into(),
                row_name: "deadline".into(),
                original: value.into(),
            },
        );
    }
    let mut page = Page::new(doc)?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    let visible = rows(&page);
    let entries: Vec<_> = visible
        .iter()
        .filter(|row| row.property.name == "deadline")
        .map(|row| {
            (
                row.property.value.as_str(),
                row.edit_target(&page.document)
                    .expect("edit")
                    .entry
                    .as_str(),
            )
        })
        .collect();
    assert_eq!(entries, [("Friday", "first"), ("Monday", "second")]);
    Ok(())
}

#[test]
fn shared_values_follow_the_first_direct_route_and_keep_their_edit_target_across_refresh()
-> io::Result<()> {
    use ardent_core::config::Config;
    use ardent_core::properties::EditKind;
    let document = |order: [&str; 2]| {
        let mut doc = function_document(false);
        doc.tag_definitions = Config::from_yaml("schema: 1\ntag-definitions:\n  issue: {color: '#dddddd', properties: {priority: integer}}\n  urgent: {tags: [issue], color: '#ff0000'}\n  review: {tags: [issue], color: '#00ff00', properties: {priority: integer, reviewer: string}}").expect("tag definitions").tag_definitions;
        doc.tag_definitions
            .extend_format_metadata([("rust.fn".into(), FormatTag::default())].into());
        doc.tags.insert(1, order.map(String::from).into());
        let properties = Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("function");
        properties[1].value = order.map(|id| format!("#{id}")).join(" ");
        for (key, name, value) in [
            ("system.root.show-when-empty", "show-when-empty", "true"),
            ("rust.fn.modifier.visibility", "visibility", "pub"),
            ("issue.priority", "issue.priority", "3"),
            ("review.priority", "review.priority", "1"),
            ("@view.rust.schedule.deadline", "deadline", "Friday"),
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
    let assert_priorities = |page: &Page, issue_route: &str| {
        let visible = rows(page);
        assert!(
            !visible
                .iter()
                .any(|row| row.section.as_deref() == Some("#issue"))
        );
        let mut section = "#rust.fn";
        let mut priorities = Vec::new();
        for row in &visible {
            if let Some(label) = &row.section {
                section = label;
            }
            if let Some(key) = row
                .declaration
                .as_deref()
                .filter(|key| key.ends_with(".priority"))
            {
                priorities.push((
                    section,
                    key,
                    row.edit_target(&page.document)
                        .expect("stored value")
                        .field
                        .as_str(),
                ));
            }
        }
        assert_eq!(
            priorities,
            [
                (issue_route, "issue.priority", "issue.priority"),
                ("#review", "review.priority", "review.priority"),
            ]
        );
    };
    assert_priorities(&page, "#urgent");
    focus(&mut page, &["issue.priority"]);
    let mut reordered = Page::new(document(["review", "urgent"]))?;
    reordered.restore(page);
    let cursor = reordered.cursor.as_ref().expect("restored selection");
    assert_eq!(cursor.folds.selected, ["issue.priority"]);
    assert_eq!(reordered.selected_node_property(cursor), Some((1, 4)));
    assert_priorities(&reordered, "#review");
    let mut doc = document(["urgent", "review"]);
    doc.tag_definitions.extend_format_metadata(
        [(
            "rust.fn".into(),
            FormatTag {
                tags: vec!["issue".into()],
                ..Default::default()
            },
        )]
        .into(),
    );
    let mut type_first = Page::new(doc)?;
    type_first.restore(reordered);
    assert_priorities(&type_first, "#rust.fn");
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
        doc.tags.insert(2, order.map(String::from).into());
        doc
    };
    let mut page = Page::new(document(["urgent", "later"]))?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    let child = page.document.outline.nodes[2].path.clone();
    let target = ["@children/rust.fn", &child, "shared.priority"];
    unfold(&mut page, &target[..1]);
    unfold(&mut page, &target[..2]);
    focus(&mut page, &target);
    let mut refreshed = Page::new(document(["later", "urgent"]))?;
    refreshed.restore(page);
    let cursor = refreshed.cursor.as_ref().expect("retained cursor");
    assert_eq!(refreshed.selected_node_property(cursor), Some((2, 4)));
    assert_eq!(cursor.folds.selected, target);
    Ok(())
}

#[test]
fn a_tag_without_local_values_still_unfolds_its_definition_after_refresh() -> io::Result<()> {
    let mut page = function_view(false)?;
    unfold(&mut page, &["system.root.tags"]);
    unfold(&mut page, &["system.root.tags", "layout"]);
    let mut doc = function_document(false);
    doc.tag_definitions
        .extend_format_metadata([("layout".into(), FormatTag::default())].into());
    let mut refreshed = Page::new(doc)?;
    refreshed.restore(page);
    let cursor = refreshed.cursor.as_ref().expect("selected tag");
    assert_eq!(cursor.folds.selected, ["system.root.tags", "layout"]);
    let visible = rows(&refreshed);
    assert!(visible[cursor.folds.position(&visible, cursor.row)].expandable());
    refreshed.navigate_property(Action::Fold);
    refreshed.navigate_property(Action::Fold);
    assert_eq!(
        refreshed
            .cursor
            .as_ref()
            .expect("selected list")
            .folds
            .selected,
        ["system.root.tags"]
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
    doc.tags.remove(&1);
    let mut page = Page::new(doc)?;
    page.tree.navigate(Action::Next);
    page.show_properties();
    let colored = |page: &Page, name: &str, value: &str| {
        let visible = rows(page);
        let row = visible
            .iter()
            .find(|row| row.property.name == name && row.property.value == value)
            .expect("visible row");
        row.value_tag_colors(&page.document, value)
    };
    assert!(colored(&page, "children", "where, helper.1, helper.2").is_empty());
    unfold(&mut page, &["@children/rust.fn"]);
    assert!(colored(&page, "", "helper.2").is_empty());
    let helper = page.document.outline.nodes[4].path.clone();
    unfold(&mut page, &["@children/rust.fn", &helper]);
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
    assert_eq!(
        children
            .list_preview(&page.document.tag_definitions)
            .as_deref(),
        Some(r#"["🍎, note", helper]"#)
    );
    assert!(
        children
            .value_tag_colors(&page.document, &children.property.value)
            .is_empty()
    );
    Ok(())
}

#[test]
fn action_tag_displays_its_declared_children_and_actions_in_the_tag_group() -> io::Result<()> {
    let page = Page::new(function_document(false))?;
    let rows = page.fold_rows(
        PropertyList::Modal,
        Some(InspectionRows::Tag("system.action")),
        &Folds::default(),
    );
    assert_eq!(rows.first().and_then(|row| row.section.as_deref()), None);
    assert!(
        !rows
            .iter()
            .any(|row| row.section.as_deref() == Some("#system.root")
                || row.property.name == "properties")
    );
    for key in [
        "system.tag.final",
        "system.tag.children",
        "system.tag.actions",
        "system.root.name",
        "system.root.show-when-empty",
    ] {
        let row = rows
            .iter()
            .position(|row| row.declaration.as_deref() == Some(key))
            .expect("directly inspectable property");
        let section = rows[..row]
            .iter()
            .rev()
            .find_map(|r| r.section.as_deref())
            .unwrap_or("#system.root");
        assert_eq!(
            section,
            if key.starts_with("system.tag.") {
                "#system.tag"
            } else {
                "#system.root"
            },
            "{key}"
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
            prototypes: Vec::new(),
            node: path.into(),
            tag: "system.root".into(),
        },
        offers.iter(),
        &[],
        &page.document.tag_definitions,
    );
    let Contents::Action(_, fields, _) = &groups[0].3 else {
        return Err(io::Error::other("expected delete action"));
    };
    let inspected = InspectionRows::Action("@delete-node", fields);
    let folds = Folds::default();
    let rows = page.fold_rows(PropertyList::Modal, Some(inspected), &folds);
    assert!(
        rows.iter()
            .any(|row| row.section.as_deref() == Some("#system.action"))
    );
    assert!(
        !rows
            .iter()
            .any(|row| matches!(row.section.as_deref(), Some("#system.tag" | "#system.root")))
    );
    assert!(rows.iter().all(|r| r.property.name != "offered"));
    let inherited = rows
        .iter()
        .find(|r| r.path == ["system.tag.actions"])
        .expect("action catalog");
    assert!(inherited.property.value.contains("@set-property"));
    let mut expanded = Folds::default();
    expanded.opened.insert(inherited.path.clone());
    let nested = page.fold_rows(PropertyList::Modal, Some(inspected), &expanded);
    assert!(
        nested
            .iter()
            .any(|r| r.path == ["system.tag.actions", "set-property"])
    );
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
    assert_eq!(info.title, "system.action.enabled");
    let metadata = page.fold_rows(PropertyList::Modal, Some(info.source()), &folds);
    assert!(
        metadata
            .iter()
            .any(|r| r.declaration.as_deref() == Some("system.property.type")
                && r.property.name == "type"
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
    folds.opened.insert(vec!["system.root.tags".into()]);
    folds
        .opened
        .insert(vec!["system.root.tags".into(), "review".into()]);
    let rows = page.fold_rows(
        PropertyList::Modal,
        Some(InspectionRows::Tag("owner")),
        &folds,
    );
    let tags = rows
        .iter()
        .find(|row| row.path == ["system.root.tags"])
        .expect("tags row");
    assert_eq!(tags.declaration.as_deref(), Some("system.root.tags"));
    assert_eq!(tags.property.value, "#base #review");
    let reference = rows
        .iter()
        .find(|row| row.path == ["system.root.tags", "review"])
        .expect("tag reference");
    let mut selected = folds;
    selected.selected.clone_from(&reference.path);
    let inspect = |kind| {
        page.selected_inspection(
            kind,
            PropertyList::Modal,
            Some(InspectionRows::Tag("owner")),
            reference.root,
            &selected,
        )
        .expect("reference inspection")
    };
    let declaration = inspect(super::super::InspectionKind::Tag);
    let target: Vec<_> = page
        .fold_rows(
            PropertyList::Modal,
            Some(declaration.source()),
            &Folds::default(),
        )
        .iter()
        .map(row_signature)
        .collect();
    let nested: Vec<_> = rows
        .iter()
        .filter(|row| row.path.len() == 3 && row.path[..2] == ["system.root.tags", "review"])
        .map(row_signature)
        .collect();
    assert_eq!(
        nested,
        target
            .into_iter()
            .filter(|(_, _, heading)| heading.is_none())
            .collect::<Vec<_>>()
    );
    let setting = inspect(super::super::InspectionKind::Property);
    let metadata = page.fold_rows(
        PropertyList::Modal,
        Some(setting.source()),
        &Folds::default(),
    );
    let required = metadata
        .iter()
        .find(|row| row.property.name == "required")
        .expect("reference setting");
    assert_eq!(required.property.value, "false");
    assert!(
        !rows
            .iter()
            .any(|row| row.property.name == "tag-applications")
    );
    Ok(())
}
