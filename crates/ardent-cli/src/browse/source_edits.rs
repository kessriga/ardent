//! Attach the current component's source actions to the corresponding rows in the common property editor.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::io;

use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::{
    actions::{ArgumentEditor, PropertyEdit},
    outline,
};
use ardent_format::{ContentEdit, FormatPlugin};
use ardent_tui::Document;

use super::details::EditableProperties;
use crate::sync::actions;

pub(super) fn attach(
    doc: &mut Document,
    plugin: &mut FormatPlugin,
    supported: &mut EditableProperties,
    content_edits: &BTreeMap<usize, ContentEdit>,
    disabled: &BTreeMap<String, BTreeSet<String>>,
    fallback_content: &BTreeSet<usize>,
) -> io::Result<()> {
    let source_indices: BTreeMap<_, _> = doc
        .outline
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.source_range().is_some())
        .enumerate()
        .map(|(source, (display, _))| (display, source))
        .collect();
    let paths: BTreeMap<_, _> = doc
        .outline
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.path.as_str(), i))
        .collect();
    let mut children = BTreeMap::<&str, Vec<usize>>::new();
    if matches!(supported, EditableProperties::PerOwner(_)) {
        for &i in source_indices.keys() {
            let node = &doc.outline.nodes[i];
            if let Some(path) = outline::parent_path(&node.path) {
                children.entry(path).or_default().push(i);
            }
        }
    }
    let mut rows = BTreeMap::<usize, Vec<(usize, &String)>>::new();
    for (&(node, row), key) in &doc.declarations {
        let path = &doc.outline.nodes[node].path;
        if disabled
            .get(path)
            .is_some_and(|keys| keys.contains(&format!("set-property {key}")))
        {
            continue;
        }
        if !doc.edits.contains_key(&(node, row)) && permitted(doc, node, key)? {
            rows.entry(node).or_default().push((row, key));
        }
    }

    let mut targets = Vec::new();
    for (node, rows) in rows {
        let Some(&source) = source_indices.get(&node) else {
            continue;
        };
        let item = &doc.outline.nodes[node];
        let keys = match supported {
            EditableProperties::Batch(index) => {
                let Some(keys) = index.get(&source) else {
                    continue;
                };
                batch_keys(doc, node, keys)?
            }
            EditableProperties::PerOwner(cache) => {
                let parent = outline::parent_path(&item.path)
                    .and_then(|p| paths.get(p))
                    .and_then(|i| source_indices.get(i))
                    .copied();
                let direct = children
                    .get(item.path.as_str())
                    .map_or(&[][..], Vec::as_slice);
                fallback_keys(doc, node, source, parent, direct, |owner| {
                    let edits = match cache.entry(owner) {
                        Entry::Occupied(entry) => entry.into_mut(),
                        Entry::Vacant(entry) => entry.insert(
                            plugin
                                .property_edits(&doc.bytes, owner)
                                .map_err(io::Error::other)?,
                        ),
                    };
                    Ok(edits.clone())
                })?
            }
        };
        for (row, key) in rows {
            if !keys.contains(key) {
                continue;
            }
            let property = &doc.properties[&node][row];
            let content = (key == "system.node.content")
                .then(|| content_edits.get(&source))
                .flatten();
            if let Some(edit) = content
                && (edit.range.start < item.range.start || edit.range.end > item.range.end)
            {
                return Err(io::Error::other(
                    "content edit is outside the selected node",
                ));
            }
            let field = key
                .rsplit_once('.')
                .map_or(key.as_str(), |(_, field)| field);
            targets.push((
                (node, row),
                EditTarget {
                    kind: EditKind::Source {
                        revision: doc.action_revision.clone(),
                        editor: if content.is_some_and(|edit| edit.multiline) {
                            ArgumentEditor::Multiline
                        } else {
                            ArgumentEditor::SingleLine
                        },
                    },
                    file: actions::source_file(&item.path),
                    node: item.path.clone(),
                    plugin: plugin.name.clone(),
                    entry: String::new(),
                    field: field.to_owned(),
                    row_name: key.clone(),
                    original: if let Some(edit) = content {
                        edit.initial.clone()
                    } else if key == "system.node.content" && fallback_content.contains(&node) {
                        String::new()
                    } else {
                        property.value.clone()
                    },
                },
            ));
        }
    }
    doc.edits.extend(targets);
    Ok(())
}

fn assigned(doc: &Document, node: usize) -> Vec<String> {
    doc.tags.get(&node).cloned().unwrap_or_default()
}

fn permitted(doc: &Document, node: usize, key: &str) -> io::Result<bool> {
    let kind = &doc.outline.nodes[node].type_tag;
    if !doc.tag_definitions.is_format_member(kind, key) {
        return Ok(false);
    }
    doc.tag_definitions
        .grants_property(kind, &assigned(doc, node), key)
        .map_err(io::Error::other)
}

fn batch_keys(doc: &Document, node: usize, keys: &[String]) -> io::Result<BTreeSet<String>> {
    let mut supported = BTreeSet::new();
    for key in keys {
        if permitted(doc, node, key)? {
            supported.insert(key.clone());
        }
    }
    Ok(supported)
}

fn fallback_keys(
    doc: &Document,
    node: usize,
    source: usize,
    parent: Option<usize>,
    children: &[usize],
    mut edits: impl FnMut(usize) -> io::Result<Vec<PropertyEdit>>,
) -> io::Result<BTreeSet<String>> {
    let mut grants = Vec::new();
    for owner in [Some(source), parent].into_iter().flatten() {
        let direct = children.iter().copied().filter(|_| owner == source);
        let candidates = std::iter::once(node)
            .chain(direct)
            .map(|i| (i, &doc.outline.nodes[i]));
        grants.extend(actions::owner_grants(
            owner,
            edits(owner)?,
            candidates,
            &doc.tag_definitions,
            |i, _| Ok(assigned(doc, i)),
        )?);
    }
    if !actions::unambiguous(&grants) {
        return Ok(BTreeSet::new());
    }
    Ok(grants
        .into_iter()
        .filter(|g| g.target == node)
        .map(|g| g.edit.key())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{browse, sync};
    use ardent_core::layout::ARDENT_DIR;
    use std::{error::Error, fs, path::Path};

    #[test]
    fn qualified_actions_share_a_local_name_but_require_an_unambiguous_target() -> io::Result<()> {
        use ardent_core::outline::{Outline, ScannedNode};
        use ardent_core::tags::{FormatTag, MemberDefinition, ValueType};

        let tag = |name: &str, tags| FormatTag {
            tags,
            properties: [("value".into(), MemberDefinition::Type(ValueType::String))]
                .into_iter()
                .collect(),
            set_properties: vec![format!("demo.{name}.value")],
            ..Default::default()
        };
        let scan = |kind: &str, children| ScannedNode {
            kind: kind.into(),
            label: kind.into(),
            declared_name: true,
            range: 0..1,
            label_ranges: vec![],
            children,
        };
        let mut doc = Document {
            reference_choices: Default::default(),
            tag_choices: None,
            property_catalog: None,
            property_uses: Default::default(),
            source_unsets: Default::default(),
            orphaned_references: Default::default(),
            tag_entries: Default::default(),
            local_members: Default::default(),
            action_revision: String::new(),
            highlights: Default::default(),
            properties: Default::default(),
            hidden_empty_nodes: Default::default(),
            names: Default::default(),
            expressions: Default::default(),
            tags: Default::default(),
            declarations: [((1, 0), "demo.derived.value".into())].into(),
            tag_definitions: Default::default(),
            view_declarations: Default::default(),
            declaration_errors: Vec::new(),
            invariant_failures: Default::default(),
            property_errors: Default::default(),
            tag_results: Default::default(),
            local_values: Default::default(),
            empty_strings: Default::default(),
            property_definitions: Default::default(),
            value_types: Default::default(),
            diagnostics: Vec::new(),
            edits: Default::default(),
            outline: Outline::build(
                "demo",
                "file",
                b"a",
                &[scan("derived", vec![scan("base", vec![])])],
            ),
            bytes: vec![b'a'],
        };
        doc.tag_definitions.extend_format_metadata(
            [
                ("demo.base".into(), tag("base", vec![])),
                (
                    "demo.derived".into(),
                    tag("derived", vec!["demo.base".into()]),
                ),
            ]
            .into(),
        );
        let keys = ["demo.base.value".into(), "demo.derived.value".into()];
        let action = |target: &str| PropertyEdit {
            target_type: format!("demo.{target}"),
            property: "value".into(),
            range: 0..1,
            constraint: String::new(),
        };
        assert_eq!(batch_keys(&doc, 1, &keys[1..])?, [keys[1].clone()].into());
        assert_eq!(batch_keys(&doc, 1, &keys)?, keys.clone().into());
        assert_eq!(
            fallback_keys(&doc, 1, 1, None, &[2], |_| Ok(vec![action("derived")]))?,
            [keys[1].clone()].into()
        );
        // Owner and parent each export an action for the same local field on the selected node.
        assert_eq!(
            fallback_keys(&doc, 1, 1, Some(0), &[2], |owner| Ok(vec![action(
                if owner == 1 { "derived" } else { "base" }
            )]))?,
            keys.into()
        );
        // The owner's inherited action matches both the selection and its child.
        assert!(
            fallback_keys(&doc, 1, 1, Some(0), &[2], |owner| Ok(vec![action(
                if owner == 1 { "base" } else { "derived" }
            )]))?
            .is_empty()
        );
        Ok(())
    }

    #[test]
    fn editor_uses_the_same_qualified_grant_and_revision_as_a_source_action()
    -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        let root = project.path();
        let dir = root.join(ARDENT_DIR);
        let installed = dir.join("plugins/rust");
        fs::create_dir_all(&installed)?;
        let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/rust");
        for file in ["plugin.yaml", "format.wasm"] {
            fs::copy(release.join(file), installed.join(file))?;
        }
        let source = "fn reset() {}\ntrait Tick { fn tick(&self); }\n";
        fs::write(root.join("lib.rs"), source)?;
        fs::write(dir.join("config.yaml"), "schema: 1\nformats: {rust: {}}\n")?;
        let session = sync::Project::new(root);
        let report = sync::run_at(&session, sync::Run::Browse { verify: None })
            .map_err(|error| io::Error::other(error.to_string()))?;
        let mut plugins = browse::DocumentPlugins::new(report.browse_formats);
        let load =
            |plugins: &mut browse::DocumentPlugins| browse::load(root, "lib.rs", plugins, |_| {});
        let mut doc = load(&mut plugins)?;
        for (path, expected) in [
            ("lib.rs#fn reset", "@set-property system.root.name"),
            ("lib.rs#fn reset/params", ""),
            ("lib.rs#fn reset/body", "@set-property system.node.content"),
            ("lib.rs#trait Tick/fn tick/body", ""),
            (
                "lib.rs#trait Tick/fn tick/params/self",
                "@set-property rust.receiver.receiver-form",
            ),
        ] {
            let index = doc
                .outline
                .nodes
                .iter()
                .position(|node| node.path == path)
                .expect(path);
            assert_eq!(doc.node_edit_action(index), Some(expected), "{path}");
        }
        let batched = doc.edits.clone();
        doc.edits
            .retain(|_, edit| !matches!(edit.kind, EditKind::Source { .. }));
        let mut per_owner = EditableProperties::PerOwner(BTreeMap::new());
        let content = plugins.formats[0].content_edits(&doc.bytes)?;
        attach(
            &mut doc,
            &mut plugins.formats[0],
            &mut per_owner,
            &content,
            &BTreeMap::new(),
            &BTreeSet::new(),
        )?;
        assert_eq!(doc.edits, batched);
        let edit = |doc: &Document, label: &str, field: &str| {
            doc.edits
                .values()
                .find(|t| t.node.ends_with(label) && t.field == field)
                .cloned()
        };
        let visibility = edit(&doc, "#fn reset", "visibility").expect("unset function visibility");
        let return_type = edit(&doc, "#fn reset", "return-type").expect("unset return type");
        assert_eq!(return_type.original, "");
        assert!(edit(&doc, "/fn tick", "visibility").is_none());
        assert!(edit(&doc, "/fn tick", "return-type").is_some());
        let mut wrong_owner = visibility.clone();
        wrong_owner.row_name = "rust.other.visibility".into();
        assert!(sync::views::save_edit(&session, &wrong_owner, "pub", &|| true).is_err());
        assert!(sync::views::save_edit(&session, &visibility, "pub", &|| false).is_err());
        assert_eq!(fs::read_to_string(root.join("lib.rs"))?, source);
        sync::views::save_edit(&session, &return_type, "u32", &|| true)?;
        assert!(sync::views::save_edit(&session, &visibility, "pub", &|| true).is_err());
        let doc = load(&mut plugins)?;
        assert_eq!(
            edit(&doc, "#fn reset", "return-type")
                .expect("written return type")
                .original,
            "u32"
        );
        let visibility = edit(&doc, "#fn reset", "visibility").expect("latest function visibility");
        sync::views::save_edit(&session, &visibility, "pub", &|| true)?;
        assert_eq!(
            fs::read_to_string(root.join("lib.rs"))?,
            "pub fn reset() -> u32 {}\ntrait Tick { fn tick(&self); }\n"
        );
        Ok(())
    }
}
