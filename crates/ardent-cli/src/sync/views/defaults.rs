use std::collections::BTreeMap;

use ardent_core::outline::{self, Outline};
use ardent_core::tags::TagDefinitions;
use ardent_core::view::Fields;

/// Defaults resolved on actual children of the tags present in this outline.
pub(crate) struct Defaults<'a> {
    pub(crate) schema: &'a TagDefinitions,
    children: BTreeMap<usize, BTreeMap<String, String>>,
    visibility: BTreeMap<usize, bool>,
}

impl<'a> Defaults<'a> {
    pub(crate) fn resolve(
        schema: &'a TagDefinitions,
        outline: &Outline,
        tags: &BTreeMap<usize, Vec<String>>,
    ) -> Self {
        let mut defaults = Self {
            schema,
            children: BTreeMap::new(),
            visibility: tags
                .iter()
                .filter(|(_, assigned)| !assigned.is_empty())
                .map(|(&index, assigned)| {
                    (
                        index,
                        schema
                            .visibility_from(&outline.nodes[index].type_tag, assigned)
                            .value,
                    )
                })
                .collect(),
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
            tags.get(&index).into_iter().flatten().cloned().collect()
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
                && let Some(value) = kind.display_child_default(value)
            {
                self.children
                    .entry(node)
                    .or_default()
                    .insert(key.clone(), value);
            }
        }
    }

    pub(crate) fn value(&self, node: usize, key: &str) -> Option<&str> {
        self.children.get(&node)?.get(key).map(String::as_str)
    }

    pub(crate) fn show_when_empty(&self, node: usize, type_tag: &str) -> bool {
        self.value(node, "system.root.show-when-empty").map_or_else(
            || {
                self.visibility
                    .get(&node)
                    .copied()
                    .unwrap_or_else(|| self.schema.show_when_empty(type_tag))
            },
            |setting| setting == "true",
        )
    }
}
