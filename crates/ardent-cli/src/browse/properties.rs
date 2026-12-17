//! Join declaration metadata and order the displayed rows after views and formulas have consumed source properties.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use crate::sync::views::{Defaults, TagRows, ViewProperties};
use ardent_core::outline::Outline;
use ardent_core::properties::{EditKind, EditTarget, NodeProperties, Property};
use ardent_core::structure::Structure;
use ardent_core::tags::{self, PropertyDefinition, ValueType};
use ardent_core::view::FieldValue;
use ardent_tui::Document;
use std::sync::Arc;

use super::details::Details;

/// Only authored declarations are present here. Source properties and intrinsic type rows are joined in `finish`.
pub(super) fn hidden_empty_nodes(
    outline: &Outline,
    bytes: &[u8],
    authored_view_nodes: &BTreeSet<String>,
    defaults: &Defaults<'_>,
    properties: &NodeProperties,
    authored: &BTreeMap<(usize, usize), String>,
) -> BTreeSet<usize> {
    let mut hidden = BTreeSet::new();
    for (index, node) in outline.nodes.iter().enumerate().skip(1) {
        let mut show_empty = defaults.show_when_empty(index, &node.type_tag);
        let mut has_authored_data = false;
        for (&(_, row), key) in authored.range((index, 0)..=(index, usize::MAX)) {
            let value = properties.get(&index).and_then(|rows| rows.get(row));
            match key.as_str() {
                "system.root.show-when-empty" => {
                    if let Some(value) = value.and_then(|row| row.value.parse::<bool>().ok()) {
                        show_empty = value;
                    }
                }
                "system.root.tags" => {
                    has_authored_data |= value.is_some_and(|row| !row.value.is_empty())
                }
                _ => has_authored_data = true,
            }
        }
        if show_empty || has_authored_data || authored_view_nodes.contains(&node.path) {
            continue;
        }
        let source = node.source_range().and_then(|range| bytes.get(range));
        if !source.is_some_and(|source| defaults.schema.has_source_content(&node.type_tag, source))
        {
            hidden.insert(index);
        }
    }
    hidden
}

pub(super) struct PropertyProjection {
    pub local_values: BTreeMap<(usize, usize), Option<FieldValue>>,
    pub definitions: BTreeMap<String, PropertyDefinition>,
    pub empty_strings: BTreeSet<(usize, usize)>,
}

struct DisplayRow {
    property: Property,
    key: Option<String>,
    edit: Option<EditTarget>,
    supplied: bool,
}

impl DisplayRow {
    fn intrinsic(key: &str, value: String) -> Self {
        Self {
            property: Property {
                name: key.rsplit('.').next().unwrap_or(key).into(),
                value,
                inline: false,
            },
            key: Some(key.into()),
            edit: None,
            supplied: true,
        }
    }
}

pub(super) fn finish(
    structure: &Structure,
    details: &Details,
    tag_rows: &TagRows,
    defaults: &Defaults<'_>,
    view: &mut ViewProperties,
) -> PropertyProjection {
    let properties = Arc::make_mut(&mut view.rows);
    let declarations = &mut view.declarations;
    let edits = &mut view.edits;
    let declared = |id: &String| view.view_declarations.get(id).unwrap_or(id).clone();
    let schema = defaults.schema;
    let mut definitions = BTreeMap::new();
    let mut empty_strings = BTreeSet::new();
    let mut local_values = BTreeMap::new();
    let mut type_members = BTreeMap::new();
    for (node, item) in structure.outline.nodes.iter().enumerate() {
        let rows = properties.entry(node).or_default();
        let local = tag_rows.local.get(&node);
        let definition_for = |key: &str| {
            if let Some(name) = key.strip_prefix("@self.") {
                let mut definition = local?.get(name)?.property_definition();
                definition.required |= tag_rows
                    .requires
                    .get(&node)
                    .is_some_and(|keys| keys.iter().any(|k| k == key));
                return Some(definition);
            }
            schema
                .declared_property_definition(key)
                .or_else(|| details.definitions.get(key).cloned())
        };
        let mut order = BTreeMap::new();
        let mut local_names = BTreeMap::new();
        let mut include = |key: &str| {
            let position = order.len();
            order.entry(key.to_owned()).or_insert(position);
        };
        let type_tag = if schema.contains_tag(&item.type_tag) {
            &item.type_tag
        } else {
            "system.root"
        };
        let assigned: Vec<_> = tag_rows
            .labels
            .get(&node)
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        let inherited =
            type_members
                .entry((type_tag, assigned))
                .or_insert_with_key(|(kind, assigned)| {
                    schema
                        .property_keys(kind, assigned)
                        .or_else(|_| schema.property_keys(kind, &[]))
                        .unwrap_or_default()
                });
        for key in inherited.iter() {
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
                .unwrap_or_else(|| {
                    let key = format!("{}.{}", item.type_tag, property.name);
                    local_names.insert(key.clone(), property.name.clone());
                    key
                });
            include(&key);
            declarations.insert((node, row), key);
        }
        for key in tag_rows.members.get(&node).into_iter().flatten() {
            include(key);
        }
        let mut entries: Vec<_> = rows
            .drain(..)
            .enumerate()
            .map(|(index, property)| {
                let position = (node, index);
                DisplayRow {
                    property,
                    key: declarations.remove(&position),
                    edit: edits.remove(&position),
                    supplied: true,
                }
            })
            .collect();
        entries.push(DisplayRow::intrinsic(
            "system.root.base",
            item.type_tag.clone(),
        ));
        let visibility = "system.root.show-when-empty";
        if !entries
            .iter()
            .any(|entry| entry.key.as_deref() == Some(visibility))
        {
            let value = if tag_rows
                .owned_empty
                .get(&node)
                .is_some_and(|keys| keys.contains(visibility))
            {
                String::new()
            } else {
                defaults.show_when_empty(node, &item.type_tag).to_string()
            };
            entries.push(DisplayRow::intrinsic(visibility, value));
        }

        // Placeholders exist only in the display document. Views and formulas consume the supplied values.
        let mut present = BTreeSet::new();
        let mut repeated = BTreeSet::new();
        for id in entries.iter().filter_map(|row| row.key.as_ref()) {
            let key = declared(id);
            if !present.insert(key.clone()) {
                repeated.insert(key);
            }
        }
        // The inspector resolves actions and fixed children for each contributing tag.
        for key in order.keys().filter(|key| {
            !matches!(key.as_str(), "system.tag.actions" | "system.tag.children")
                && !present.contains(*key)
        }) {
            let Some(definition) = definition_for(key) else {
                continue;
            };
            let value = if tag_rows
                .owned_empty
                .get(&node)
                .is_some_and(|keys| keys.contains(key))
                || view.unset.owns_empty(node, key)
            {
                (key == "system.node.label").then(String::new)
            } else if key == "system.root.name" {
                Some(item.name().to_owned())
            } else {
                defaults.value(node, key).map(str::to_owned).or_else(|| {
                    schema.prototype_value(
                        type_tag,
                        tag_rows
                            .labels
                            .get(&node)
                            .map(Vec::as_slice)
                            .unwrap_or_default(),
                        key,
                    )
                })
            };
            entries.push(DisplayRow {
                key: Some(key.clone()),
                supplied: value.is_some(),
                edit: view
                    .unset
                    .target(key, node, item, &structure.outline.nodes[0].label),
                property: Property {
                    name: key.clone(),
                    value: value.unwrap_or_default(),
                    inline: definition.inline,
                },
            });
        }

        for entry in &entries {
            if let Some(key) = &entry.key {
                let declaration = declared(key);
                if !order.contains_key(&declaration) || repeated.contains(&declaration) {
                    local_names.insert(key.clone(), entry.property.name.clone());
                }
            }
        }
        entries.sort_by_cached_key(|entry| {
            let Some(key) = &entry.key else {
                return (false, false, usize::MAX);
            };
            let declaration = declared(key);
            (
                declaration.starts_with("@self."),
                schema.property_view(&declaration).is_some(),
                order.get(&declaration).copied().unwrap_or(usize::MAX),
            )
        });
        for key in order.keys() {
            local_names
                .entry(key.clone())
                .or_insert_with(|| key.rsplit('.').next().unwrap_or(key).to_owned());
        }
        let labels = tags::label_suffixes(
            local_names
                .iter()
                .map(|(key, local)| (key.as_str(), local.as_str())),
        );
        for DisplayRow {
            property: mut row,
            key,
            edit,
            supplied,
        } in entries
        {
            let position = (node, rows.len());
            if let Some(key) = key {
                let declaration = declared(&key);
                if declaration == "system.root.tags"
                    && let Some(entry) = tag_rows.writable_entries.get(&node)
                {
                    let tags = tag_rows.authored.get(&node).cloned().unwrap_or_default();
                    edits.insert(
                        position,
                        EditTarget {
                            kind: EditKind::AssignedTags {
                                type_tag: item.type_tag.clone(),
                                fingerprint: item.fingerprint.clone(),
                                original: tags.clone(),
                                tags,
                            },
                            file: structure.outline.nodes[0].label.clone(),
                            node: item.path.clone(),
                            plugin: tags::TAG_VIEW.into(),
                            entry: entry.clone(),
                            field: "system.root.tags".into(),
                            row_name: "system.root.tags".into(),
                            original: row.value.clone(),
                        },
                    );
                }
                let local_key = declaration.strip_prefix("@self.").and_then(|name| {
                    tag_rows
                        .writable_entries
                        .get(&node)
                        .map(|id| format!("@self:{id}.{name}"))
                });
                let definition_key = local_key.clone().unwrap_or_else(|| declaration.clone());
                if let Entry::Vacant(slot) = definitions.entry(definition_key.clone())
                    && let Some(definition) = definition_for(&declaration)
                {
                    slot.insert(definition);
                }
                let local = match edit.as_ref().map(|t| t.kind.writer()) {
                    Some(EditKind::Tag { original, .. }) => Some(Some(original.clone())),
                    _ if tag_rows
                        .owned_empty
                        .get(&node)
                        .is_some_and(|keys| keys.contains(&declaration)) =>
                    {
                        Some(None)
                    }
                    _ if supplied && present.contains(&declaration) => definitions
                        .get(&definition_key)
                        .and_then(|d| d.kind()?.parse(&row.value))
                        .map(Some),
                    _ => None,
                };
                if let Some(value) = local {
                    local_values.insert(position, value);
                }
                if let Some(definition) = definitions.get(&definition_key)
                    && schema.formula(definition) == Some("union(this)")
                    && let Some(kind) = definition.kind()
                {
                    let assigned = tag_rows
                        .labels
                        .get(&node)
                        .map(Vec::as_slice)
                        .unwrap_or_default();
                    row.value = schema
                        .union_value(
                            type_tag,
                            assigned,
                            &declaration,
                            kind,
                            local_values.get(&position).and_then(Option::as_ref),
                        )
                        .and_then(|v| kind.display(&v))
                        .unwrap_or_default();
                }
                if supplied
                    && row.value.is_empty()
                    && matches!(
                        definitions
                            .get(&definition_key)
                            .and_then(PropertyDefinition::kind),
                        Some(ValueType::String | ValueType::Plugin(_))
                    )
                {
                    empty_strings.insert(position);
                }
                let label_key = if repeated.contains(&declaration) {
                    &key
                } else {
                    &declaration
                };
                if let Some(label) = labels
                    .get(label_key.as_str())
                    .or_else(|| labels.get(key.as_str()))
                {
                    row.name = (*label).to_owned();
                }
                declarations.insert(position, local_key.unwrap_or(key));
            }
            if let Some(edit) = edit {
                edits.insert(position, edit);
            }
            rows.push(row);
        }
    }
    PropertyProjection {
        local_values,
        definitions,
        empty_strings,
    }
}

/// Capture the inherited or stored text used by save validation before rendering tag expressions.
pub(super) fn attach_unset(doc: &mut Document, file: &str) {
    let mut member_cache = BTreeMap::new();
    let mut label_cache = BTreeMap::new();
    for (&node, entry) in &doc.tag_entries {
        let item = &doc.outline.nodes[node];
        let assigned = doc.tags.get(&node).map(Vec::as_slice).unwrap_or_default();
        let members = member_cache
            .entry((&item.type_tag, assigned))
            .or_insert_with_key(|(kind, assigned)| {
                doc.tag_definitions
                    .writable_instance_members(kind, assigned)
                    .ok()
            });
        let Some(members) = members else { continue };
        for (&position, key) in doc.declarations.range((node, 0)..=(node, usize::MAX)) {
            let local = key.strip_prefix("@self:").and_then(|id| id.split_once('.'));
            let (field, declaration) = if let Some((id, name)) = local {
                if id != entry {
                    continue;
                }
                let Some(kind) = doc
                    .property_definitions
                    .get(key)
                    .and_then(PropertyDefinition::kind)
                else {
                    continue;
                };
                (format!("@self.{name}"), kind)
            } else if let Some(&kind) = members.get(key) {
                (key.clone(), kind)
            } else {
                continue;
            };
            doc.edits.entry(position).or_insert_with(|| {
                let raw = &doc.properties[&node][position.1].value;
                let (original, label_formula) = if doc.local_values.get(&position) == Some(&None) {
                    (String::new(), None)
                } else if key == "system.node.label"
                    && raw.is_empty()
                    && !doc.empty_strings.contains(&position)
                {
                    label_cache
                        .entry((&item.type_tag, assigned))
                        .or_insert_with(|| {
                            doc.tag_definitions
                                .computed_label_for_edit(&item.type_tag, assigned)
                        })
                        .clone()
                } else {
                    (raw.clone(), None)
                };
                EditTarget {
                    kind: EditKind::UnsetTag {
                        label_formula,
                        type_tag: item.type_tag.clone(),
                        declaration,
                        fingerprint: item.fingerprint.clone(),
                    },
                    file: file.into(),
                    node: item.path.clone(),
                    plugin: tags::TAG_VIEW.into(),
                    entry: entry.clone(),
                    row_name: field.clone(),
                    field,
                    original,
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{error::Error, time::SystemTime};

    use ardent_core::{config::Config, structure::Stamp};

    use super::*;

    #[test]
    fn keeps_missing_and_supplied_values_in_the_property_viewer() -> Result<(), Box<dyn Error>> {
        let config = Config::browse_settings(
            "
schema: 1
tag-extensions:
  system.property: {show-when-empty: false}
tag-definitions:
  review:
    color: '#888888'
    properties:
      note: string
      hint: {type: string, inline: true, show-when-empty: true}
      missing: string
      done: boolean
      count: integer",
        )?;
        let structure = Structure::new(
            Stamp {
                size: 0,
                mtime: SystemTime::UNIX_EPOCH,
                hash: String::new(),
                format: "txt".into(),
                format_version: String::new(),
                format_hash: String::new(),
            },
            Outline::build("txt", "test.txt", b"", &[]),
        );
        let members = [
            "review.note",
            "review.hint",
            "review.missing",
            "review.done",
            "review.count",
            "@self.last",
        ];
        let supplied = [
            ("system.root.tags", ""),
            ("review.note", ""),
            ("review.done", "false"),
            ("review.count", "0"),
            ("scanner-property", "native"),
        ];
        let declarations = supplied
            .iter()
            .enumerate()
            .map(|(i, (k, _))| ((0, i), (*k).to_owned()))
            .collect();
        let properties = NodeProperties::from([(
            0,
            supplied
                .into_iter()
                .map(|(key, value)| Property {
                    name: key.into(),
                    value: value.into(),
                    inline: false,
                })
                .collect(),
        )]);
        let mut view = ViewProperties {
            unset: Default::default(),
            rows: Arc::new(properties),
            edits: Default::default(),
            declarations,
            view_declarations: Default::default(),
        };
        let edit = EditTarget {
            kind: EditKind::Stored,
            file: "test.txt".into(),
            node: "test.txt".into(),
            plugin: "review".into(),
            entry: "example".into(),
            field: "done".into(),
            row_name: "done".into(),
            original: "false".into(),
        };
        view.edits.insert((0, 2), edit.clone());
        let projection = finish(
            &structure,
            &Details::default(),
            &TagRows {
                members: [(0, members.map(str::to_owned).into())].into(),
                local: [(
                    0,
                    [(
                        "last".into(),
                        tags::MemberDefinition::Type(ValueType::String),
                    )]
                    .into_iter()
                    .collect(),
                )]
                .into(),
                writable_entries: [(0, "abcd".into())].into(),
                ..TagRows::default()
            },
            &Defaults::resolve(
                &config.tag_definitions,
                &structure.outline,
                &BTreeMap::new(),
            ),
            &mut view,
        );
        let done = view
            .declarations
            .iter()
            .find(|(_, key)| *key == "review.done")
            .expect("done row")
            .0;
        assert_ne!(*done, (0, 2));
        assert_eq!(view.edits.get(done), Some(&edit));
        assert_eq!(view.rows[&done.0][done.1].value, edit.original);
        let explicit_empty: Vec<_> = projection
            .empty_strings
            .iter()
            .map(|pos| view.declarations[pos].as_str())
            .collect();
        assert_eq!(explicit_empty, ["review.note"]);
        let properties = view.rows;
        let shown: Vec<_> = properties[&0]
            .iter()
            .map(|row| (row.name.as_str(), row.value.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("base", "txt.file"),
                ("tags", ""),
                ("description", ""),
                ("show-when-empty", "true"),
                ("commands", ""),
                ("name", "test.txt"),
                ("note", ""),
                ("hint", ""),
                ("missing", ""),
                ("done", "false"),
                ("count", "0"),
                ("scanner-property", "native"),
                ("last", ""),
            ]
        );
        assert!(
            properties[&0]
                .iter()
                .any(|row| row.name == "hint" && row.inline)
        );
        Ok(())
    }
}
