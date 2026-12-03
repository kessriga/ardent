//! Join declaration metadata and order the displayed rows after views and formulas have consumed source properties.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use ardent_core::outline::{self, Outline};
use ardent_core::properties::{EditTargets, NodeProperties, Property};
use ardent_core::structure::Structure;
use ardent_core::tags::{self, PropertyDefinition, TagDefinitions};
use ardent_core::theme::Rgb;
use ardent_core::view::Fields;

use super::details::Details;

/// Defaults resolved on actual children of the tags present in this outline.
pub(super) struct Defaults<'a> {
    schema: &'a TagDefinitions,
    children: BTreeMap<usize, BTreeMap<String, String>>,
}

impl<'a> Defaults<'a> {
    pub(super) fn resolve(
        schema: &'a TagDefinitions,
        outline: &Outline,
        tags: &BTreeMap<usize, Vec<(String, Rgb)>>,
    ) -> Self {
        let mut defaults = Self {
            schema,
            children: BTreeMap::new(),
        };
        if !schema.has_child_defaults() {
            return defaults;
        }
        let mut direct = BTreeMap::<&str, Vec<usize>>::new();
        for (index, node) in outline.nodes.iter().enumerate() {
            if let Some(parent) = outline::parent_path(&node.path) {
                direct.entry(parent).or_default().push(index);
            }
        }
        let assigned = |index: usize| -> Vec<String> {
            tags.get(&index)
                .into_iter()
                .flatten()
                .map(|(id, _)| id.clone())
                .collect()
        };
        for (parent, node) in outline.nodes.iter().enumerate() {
            let Some(indices) = direct.remove(node.path.as_str()) else {
                continue;
            };
            let Ok(rules) = schema.effective_child_defaults(&node.type_tag, &assigned(parent))
            else {
                continue;
            };
            if rules.is_empty() {
                continue;
            }
            for (name, children) in outline.named_children(parent, indices) {
                let Some(fields) = rules.get(name) else {
                    continue;
                };
                for child in children {
                    defaults.apply(
                        child,
                        &outline.nodes[child].type_tag,
                        &assigned(child),
                        fields,
                    );
                }
            }
        }
        defaults
    }

    fn apply(&mut self, node: usize, type_tag: &str, tags: &[String], fields: &Fields) {
        for (key, value) in fields {
            if let Ok(Some((kind, _))) = self.schema.writable_child_property(type_tag, tags, key)
                && let Some(value) = kind.display(value)
            {
                self.children
                    .entry(node)
                    .or_default()
                    .insert(key.clone(), value);
            }
        }
    }

    fn value(&self, node: usize, key: &str) -> Option<&str> {
        self.children.get(&node)?.get(key).map(String::as_str)
    }

    fn show_when_empty(&self, node: usize, type_tag: &str) -> bool {
        self.value(node, "root.show-when-empty").map_or_else(
            || self.schema.show_when_empty(type_tag),
            |setting| setting == "true",
        )
    }
}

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
                "root.show-when-empty" => {
                    if let Some(value) = value.and_then(|row| row.value.parse::<bool>().ok()) {
                        show_empty = value;
                    }
                }
                "root.tags" => has_authored_data |= value.is_some_and(|row| !row.value.is_empty()),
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

pub(super) fn finish(
    structure: &Structure,
    details: &Details,
    custom_members: &BTreeMap<usize, Vec<String>>,
    defaults: &Defaults<'_>,
    properties: &mut NodeProperties,
    declarations: &mut BTreeMap<(usize, usize), String>,
    edits: &mut EditTargets,
) -> BTreeMap<String, PropertyDefinition> {
    let schema = defaults.schema;
    let mut definitions = BTreeMap::new();
    let mut type_members = BTreeMap::new();
    for (node, item) in structure.outline.nodes.iter().enumerate() {
        let rows = properties.entry(node).or_default();
        let mut order = BTreeMap::new();
        let mut local_names = BTreeMap::new();
        let mut include = |key: &str| {
            let position = order.len();
            order.entry(key.to_owned()).or_insert(position);
        };
        for key in [
            "root.type",
            "root.tags",
            "root.description",
            "root.show-when-empty",
        ] {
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
        let type_members = type_members.entry(&item.type_tag).or_insert_with(|| {
            schema
                .inspect_tag(&item.type_tag)
                .map(|tag| tag.properties)
                .unwrap_or_default()
        });
        for key in type_members.iter() {
            include(key);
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

        let has_visibility = declarations
            .range((node, 0)..=(node, usize::MAX))
            .any(|(_, key)| key == "root.show-when-empty");
        if !has_visibility {
            declarations.insert((node, rows.len()), "root.show-when-empty".into());
            rows.push(Property {
                name: "show-when-empty".into(),
                value: defaults.show_when_empty(node, &item.type_tag).to_string(),
                inline: false,
            });
        }

        // Placeholders exist only in the display document. Views and formulas consume the supplied values.
        let present: BTreeSet<_> = declarations
            .range((node, 0)..=(node, usize::MAX))
            .map(|(_, key)| key.clone())
            .collect();
        for key in order.keys().filter(|key| !present.contains(*key)) {
            let Some(definition) = schema
                .property_definition(key)
                .or_else(|| details.definitions.get(key).cloned())
            else {
                continue;
            };
            declarations.insert((node, rows.len()), key.clone());
            rows.push(Property {
                name: key.clone(),
                value: defaults.value(node, key).unwrap_or_default().to_owned(),
                inline: definition.inline,
            });
        }

        let mut entries = Vec::with_capacity(rows.len());
        for (index, row) in rows.drain(..).enumerate() {
            let position = (node, index);
            let key = declarations.remove(&position);
            let rank = key.as_ref().and_then(|key| order.get(key)).copied();
            if let Some(key) = &key
                && rank.is_none()
            {
                local_names.insert(key.clone(), row.name.clone());
            }
            entries.push((
                rank.unwrap_or(usize::MAX),
                row,
                key,
                edits.remove(&position),
            ));
        }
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
        entries.sort_by_key(|(rank, ..)| *rank);
        for (_, mut row, key, edit) in entries {
            let position = (node, rows.len());
            if let Some(key) = key {
                if let Entry::Vacant(slot) = definitions.entry(key.clone())
                    && let Some(definition) = schema
                        .property_definition(&key)
                        .or_else(|| details.definitions.get(&key).cloned())
                {
                    slot.insert(definition);
                }
                row.name = labels[key.as_str()].to_owned();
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
  property: {show-when-empty: false}
tag-definitions:
  review:
    base: [tag]
    color: '#888888'
    properties:
      note: string
      hint: {value-type: string, inline: true, show-when-empty: true}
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
        ];
        let supplied = [
            ("root.tags", ""),
            ("review.note", ""),
            ("review.done", "false"),
            ("review.count", "0"),
        ];
        let mut declarations = supplied
            .iter()
            .enumerate()
            .map(|(i, (k, _))| ((0, i), (*k).to_owned()))
            .collect();
        let mut properties = NodeProperties::from([(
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
        finish(
            &structure,
            &Details::default(),
            &[(0, members.map(str::to_owned).into())].into(),
            &Defaults::resolve(
                &config.tag_definitions,
                &structure.outline,
                &BTreeMap::new(),
            ),
            &mut properties,
            &mut declarations,
            &mut EditTargets::new(),
        );
        let shown: Vec<_> = properties[&0]
            .iter()
            .map(|row| (row.name.as_str(), row.value.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("type", "txt.file"),
                ("tags", ""),
                ("description", ""),
                ("show-when-empty", "true"),
                ("note", ""),
                ("hint", ""),
                ("missing", ""),
                ("done", "false"),
                ("count", "0")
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
