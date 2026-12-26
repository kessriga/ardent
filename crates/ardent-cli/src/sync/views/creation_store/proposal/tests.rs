use std::collections::BTreeMap;
use std::fs;

use ardent_core::config::{self, Config};
use ardent_core::outline::{Outline, ScannedNode};
use ardent_core::tags::TAG_VIEW;
use ardent_core::view::FieldValue;
use ardent_core::{layout, structure};

use super::*;
use crate::sync::views::view_path;

#[test]
fn numbered_targets_keep_their_tags_choices_and_descendants_when_the_old_path_is_reused()
-> io::Result<()> {
    let project = tempfile::tempdir()?;
    let dir = project.path();
    let item = |range| ScannedNode {
        kind: "item".into(),
        label: "item".into(),
        declared_name: false,
        range,
        label_ranges: vec![],
        children: vec![],
    };
    let parent = |range: std::ops::Range<usize>| ScannedNode {
        children: vec![ScannedNode {
            kind: "leaf".into(),
            label: "leaf".into(),
            declared_name: true,
            ..item(range.clone())
        }],
        ..item(range)
    };
    let before = Outline::build("demo", "a.md", b"onetwo", &[parent(0..3), item(3..6)]);
    let after = Outline::build(
        "demo",
        "a.md",
        b"newonetwo",
        &[item(0..3), parent(3..6), item(6..9)],
    );
    let old = "a.md#item.1";
    let moved = "a.md#item.2";
    assert_eq!(before.nodes[1].path, old);
    assert_eq!(after.nodes[1].path, old);
    let tag_view = format!(
        "schema: 1\nentries:\n  - anchor: {{path: '{old}', fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [eligible]}}\n",
        before.nodes[1].fingerprint
    );
    layout::write_atomic(dir, view_path("a.md", TAG_VIEW), tag_view.as_bytes())?;
    let config = r#"schema: 1
tag-definitions:
  eligible: {}
  review:
    properties:
      fixed: {type: list<reference>, allowed-values: ['@[a.md#item.1]']}
      tagged: {type: list<reference>, target-tag: eligible}
"#;
    fs::write(dir.join(config::FILE_NAME), config)?;
    let definitions = Config::from_yaml(config)
        .map_err(io::Error::other)?
        .tag_definitions;
    use crate::sync::views::reference_choices::SourceRevision;
    let current = CreationChoices::from_outlines(
        dir,
        [(
            "a.md".into(),
            (
                before,
                SourceRevision {
                    action: structure::content_hash(b"onetwo"),
                    provider: "test".into(),
                },
            ),
        )]
        .into(),
        &definitions,
        std::iter::empty(),
    )?;
    let tags = ActionTags::load(dir, "a.md", Default::default())?;
    let insertion = Insertion {
        path: old.into(),
        bytes: b"newonetwo".to_vec(),
        remapped: BTreeMap::from([
            (old.into(), moved.into()),
            (moved.into(), "a.md#item.3".into()),
        ]),
        outline: after,
    };
    let proposal = ProposedCreation::new(&tags, insertion, &definitions, &Rewritten::default())?;
    let mut observed = ReviewedReferences::default();
    let refs = ProposedReferences::new(&proposal, &current);
    for (original, i) in [(old, 2), ("a.md#item.1/leaf", 3), ("a.md", 0), (moved, 4)] {
        let link = refs
            .resolve(original, &mut observed)
            .map_err(io::Error::other)?
            .ok_or_else(|| io::Error::other("missing surviving reference"))?;
        let expected = &proposal.insertion.outline.nodes[i];
        assert_eq!(link.path, expected.path);
        assert_eq!(link.fingerprint, expected.fingerprint);
    }
    assert!(
        refs.resolve("a.md#item.3", &mut observed)
            .map_err(io::Error::other)?
            .is_none()
    );
    for name in ["review.fixed", "review.tagged"] {
        let def = proposal
            .definitions
            .property_definition(name)
            .ok_or_else(|| io::Error::other("missing declaration"))?;
        assert_eq!(
            refs.targets().choices(&def, &proposal.definitions),
            [FieldValue::Text(format!("@[{moved}]"))]
        );
    }
    Ok(())
}
