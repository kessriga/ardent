//! Join declaration metadata and order the displayed rows after views and formulas have consumed source properties.
use std::collections::BTreeMap;

use ardent_core::properties::{EditKind, EditTargets, NodeProperties, Property};
use ardent_core::structure::Structure;
use ardent_core::tags::{self, PropertyDefinition, TagDefinitions};

use super::details::Details;

pub(super) fn finish(
    structure: &Structure,
    details: &Details,
    custom_members: &BTreeMap<usize, Vec<String>>,
    schema: &TagDefinitions,
    properties: &mut NodeProperties,
    declarations: &mut BTreeMap<(usize, usize), String>,
    edits: &mut EditTargets,
) -> BTreeMap<String, PropertyDefinition> {
    let mut definitions = BTreeMap::new();
    for (node, item) in structure.outline.nodes.iter().enumerate() {
        let rows = properties.entry(node).or_default();
        let mut order = BTreeMap::new();
        let mut include = |key: &str| {
            let position = order.len();
            order.entry(key.to_owned()).or_insert(position);
        };
        for key in ["root.type", "root.tags", "root.description"] {
            include(key);
        }
        for key in details.members.get(&node).into_iter().flatten() {
            include(key);
        }
        // Scanner-only providers supply their rows in display order.
        for (row, property) in details
            .properties
            .get(&node)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let key = details
                .declarations
                .get(&(node, row))
                .cloned()
                .unwrap_or_else(|| format!("{}.{}", item.type_tag, property.name));
            include(&key);
            declarations.insert((node, row), key);
        }
        for key in custom_members.get(&node).into_iter().flatten() {
            include(key);
        }
        declarations.insert((node, rows.len()), "root.type".into());
        rows.push(Property {
            name: "type".into(),
            value: item.type_tag.clone(),
            inline: false,
        });

        let mut label_keys: Vec<_> = order.keys().cloned().collect();
        let mut entries = Vec::with_capacity(rows.len());
        for (index, row) in rows.drain(..).enumerate() {
            let position = (node, index);
            let key = declarations.remove(&position);
            let rank = key.as_ref().and_then(|key| order.get(key)).copied();
            if rank.is_none() {
                label_keys.push(row.name.clone());
            }
            entries.push((
                rank.unwrap_or(usize::MAX),
                row,
                key,
                edits.remove(&position),
            ));
        }
        label_keys.sort_unstable();
        label_keys.dedup();
        let labels = tags::distinct_labels(&label_keys);
        entries.sort_by_key(|(rank, ..)| *rank);
        for (rank, mut row, key, edit) in entries {
            let position = (node, rows.len());
            if let Some(key) = key {
                definitions.entry(key.clone()).or_insert_with(|| {
                    schema
                        .property_definition(&key)
                        .or_else(|| details.definitions.get(&key).cloned())
                        .unwrap_or_else(|| {
                            let kind = if edit
                                .as_ref()
                                .is_some_and(|target| target.kind == EditKind::Formula)
                            {
                                "Dyn"
                            } else {
                                "String"
                            };
                            PropertyDefinition::new(kind, row.inline)
                        })
                });
                if rank != usize::MAX {
                    row.name = labels[key.as_str()].to_owned();
                }
                declarations.insert(position, key);
            }
            if let Some(edit) = edit {
                edits.insert(position, edit);
            }
            rows.push(row);
        }
    }
    definitions
}
