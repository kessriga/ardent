use ardent_core::actions::{CreateGrant, CreateSignature, PropertyAction};
use ardent_core::tags::FormatTag;
use ardent_core::theme::Rgb;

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
    doc.tags.insert(node, vec![("review".into(), Rgb(0, 0, 0))]);
    let snapshot = InspectedActions {
        supported: AvailableActions {
            create: vec![CreateSignature {
                child_type: "rust.comment".into(),
                arguments: vec![],
            }],
            set: vec![PropertyAction {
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
                "set rust.fn.return-type".into(),
                "create rust.obsolete".into(),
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
                action.owner.as_str(),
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
            ("rust.fn", "set visibility", false, false, false),
            ("rust.fn", "set return-type", true, false, true),
            ("review", "create rust.comment", true, true, true),
            ("rust.fn", "create rust.obsolete", false, false, true),
        ]
    );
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
            Some(("rust.fn.visibility", vec!["rust.base", "review"])),
            Some(("rust.fn.return-type", vec!["rust.base"])),
            Some(("rust.comment", vec!["review"])),
            None,
        ]
    );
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
            set: vec![PropertyAction {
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
    assert_eq!(action.owner, doc.outline.nodes[0].type_tag);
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
