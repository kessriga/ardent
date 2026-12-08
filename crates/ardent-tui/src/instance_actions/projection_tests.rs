use ardent_core::actions::{
    CreateGrant, CreateSignature, NodeAction, NodeActionOffer, NodeEditDeclaration, PrimaryAction,
    PropertyAction,
};
use ardent_core::config::Config;
use ardent_core::tags::FormatTag;

use super::*;
use crate::tests::editing_document;

#[test]
fn the_inspector_distinguishes_plugin_support_from_instance_overrides() -> io::Result<()> {
    let mut doc = editing_document("")?;
    let node = 1;
    doc.outline.nodes[node].type_tag = "rust.fn".into();
    let path = doc.outline.nodes[node].path.clone();
    let base = FormatTag {
        set_properties: vec!["rust.fn.visibility".into(), "rust.fn.return-type".into()],
        ..Default::default()
    };
    let review = FormatTag {
        actions: vec![CreateGrant::new("rust.comment".into())],
        set_properties: vec!["rust.fn.visibility".into()],
        ..Default::default()
    };
    let function = FormatTag {
        tags: vec!["rust.base".into()],
        ..Default::default()
    };
    doc.tag_definitions.extend_format_metadata(
        [
            ("rust.base".into(), base),
            ("rust.fn".into(), function),
            ("review".into(), review),
        ]
        .into(),
    );
    doc.tags.insert(node, vec!["review".into()]);
    let snapshot = InspectedActions {
        supported: AvailableActions {
            delete: Some(path.clone()),
            create: vec![CreateSignature {
                child_type: "rust.comment".into(),
                properties: vec![],
                nodes: vec![],
            }],
            set_property: vec![PropertyAction {
                node_path: path.clone(),
                property: "return-type".into(),
                declaration: "rust.fn.return-type".into(),
                constraint: "Rust type".into(),
            }],
            ..Default::default()
        },
        disabled: [(
            path,
            [
                "set-property rust.fn.return-type".into(),
                "create-node rust.obsolete".into(),
            ]
            .into(),
        )]
        .into(),
    };
    let rows = describe_instance(&doc, node, snapshot);
    let states: Vec<_> = rows
        .iter()
        .map(|action| {
            (
                action.contributors[0].as_str(),
                action.label.as_str(),
                action.supported,
                action.enabled,
                action.can_change_enabled,
            )
        })
        .collect();
    assert_eq!(
        states,
        [
            ("rust.fn", "set-property name", false, false, false),
            ("rust.fn", "add-property", true, true, false),
            ("rust.fn", "delete-node", true, true, true),
            ("rust.fn", "move-node", false, false, false),
            ("rust.fn", "set-property visibility", false, false, false),
            ("rust.fn", "set-property return-type", true, false, true),
            ("review", "create-node rust.comment", true, true, true),
            ("rust.fn", "create-node rust.obsolete", false, false, true),
        ]
    );
    let visibility = rows
        .iter()
        .find(|row| row.key == "set-property rust.fn.visibility")
        .expect("visibility");
    assert_eq!(visibility.contributors, ["rust.fn", "review"]);
    let grants = rows
        .iter()
        .map(|row| {
            row.declaration.as_ref().map(|grant| {
                (
                    grant.target.as_str(),
                    grant
                        .granted_by
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>(),
                )
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        grants,
        [
            Some(("system.root.name", vec!["system.root"])),
            Some(("", vec!["system.tag"])),
            Some(("subtree", vec!["system.node"])),
            Some(("subtree", vec!["system.node"])),
            Some(("rust.fn.visibility", vec!["rust.base", "review"])),
            Some(("rust.fn.return-type", vec!["rust.base"])),
            Some(("rust.comment", vec!["review"])),
            None,
        ]
    );
    Ok(())
}

#[test]
fn only_the_effective_contents_declaration_controls_the_instance() -> io::Result<()> {
    let mut doc = editing_document("")?;
    let node = 1;
    let primary_edit = |editor| NodeEditDeclaration {
        action: PrimaryAction::SetContents,
        editor,
    };
    let base = FormatTag {
        edit_action: Some(primary_edit(ArgumentEditor::SingleLine)),
        ..Default::default()
    };
    let derived = FormatTag {
        tags: vec!["demo.base".into()],
        edit_action: Some(primary_edit(ArgumentEditor::Multiline)),
        ..Default::default()
    };
    let note = FormatTag {
        edit_action: Some(primary_edit(ArgumentEditor::Multiline)),
        ..Default::default()
    };
    doc.tag_definitions = Config::from_yaml(
        "schema: 1\nformats: {demo: {}}\ntag-definitions:\n  review: {color: '#123456', tags: [demo.base, demo.note]}",
    )
    .expect("project tag contributing two prototypes")
    .tag_definitions;
    doc.tag_definitions.extend_format_metadata(
        [
            ("demo.base".into(), base),
            ("demo.derived".into(), derived),
            ("demo.note".into(), note),
        ]
        .into(),
    );
    doc.tags.insert(node, vec!["review".into()]);
    doc.outline.nodes[node].type_tag = "demo.derived".into();
    let path = doc.outline.nodes[node].path.clone();
    for disabled in [false, true] {
        let snapshot = InspectedActions {
            supported: AvailableActions {
                node_edits: vec![NodeActionOffer {
                    node_path: path.clone(),
                    action: NodeAction::SetContents,
                    editor: ArgumentEditor::Multiline,
                }],
                ..Default::default()
            },
            disabled: if disabled {
                [(path.clone(), ["set-contents".into()].into())].into()
            } else {
                BTreeMap::new()
            },
        };
        let actions: Vec<_> = describe_instance(&doc, node, snapshot)
            .into_iter()
            .filter(|row| row.key == "set-contents")
            .collect();
        assert_eq!(actions.len(), 3);
        for (row, target) in actions
            .iter()
            .zip(["demo.base", "demo.derived", "demo.note"])
        {
            let grant = row.declaration.as_ref().expect("contents declaration");
            assert_eq!(grant.target, target);
            assert_eq!(grant.granted_by, [target]);
            let effective = target == "demo.derived";
            assert_eq!(row.key, "set-contents");
            assert_eq!(row.can_change_enabled, effective);
            assert_eq!(row.supported, effective);
            assert_eq!(row.enabled, effective && !disabled);
        }
    }
    Ok(())
}

#[test]
fn descendant_offers_follow_the_target_nodes_grants() -> io::Result<()> {
    let mut doc = editing_document("")?;
    let node = 1;
    doc.outline.nodes[node].type_tag = "rust.fn".into();
    let function = FormatTag {
        set_properties: vec!["rust.fn.return-type".into()],
        ..Default::default()
    };
    doc.tag_definitions
        .extend_format_metadata([("rust.fn".into(), function)].into());
    let snapshot = InspectedActions {
        supported: AvailableActions {
            set_property: vec![PropertyAction {
                node_path: doc.outline.nodes[node].path.clone(),
                property: "return-type".into(),
                declaration: "rust.fn.return-type".into(),
                constraint: "Rust type".into(),
            }],
            ..Default::default()
        },
        disabled: BTreeMap::new(),
    };
    let rows = describe_instance(&doc, 0, snapshot);
    let [action] = rows.as_slice() else {
        return Err(io::Error::other("expected one descendant action"));
    };
    assert_eq!(action.contributors, [doc.outline.nodes[0].type_tag.clone()]);
    assert!(!action.can_change_enabled);
    assert_eq!(
        action
            .declaration
            .as_ref()
            .expect("target grant")
            .granted_by,
        ["rust.fn"]
    );
    Ok(())
}
