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
        base: vec!["root".into()],
        set_properties: vec!["rust.fn.visibility".into(), "rust.fn.return-type".into()],
        ..Default::default()
    };
    let review = FormatTag {
        base: vec!["tag".into()],
        actions: vec![CreateGrant::new("rust.comment".into())],
        ..Default::default()
    };
    let function = FormatTag {
        base: vec!["rust.base".into()],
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
    Ok(())
}
