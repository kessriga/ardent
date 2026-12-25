use std::collections::BTreeMap;

use super::{AssignmentError, ChildContributions, ChildDefault, TagDefinitions};
use crate::outline::{self, Outline};

/// Defaults resolved on actual children of the tags present in this outline.
pub struct Defaults<'a> {
    pub schema: &'a TagDefinitions,
    children: BTreeMap<usize, ChildContributions>,
    visibility: BTreeMap<usize, bool>,
}

impl<'a> Defaults<'a> {
    pub fn resolve(
        schema: &'a TagDefinitions,
        outline: &Outline,
        tags: &BTreeMap<usize, Vec<String>>,
    ) -> Result<Self, AssignmentError> {
        let mut visibility = BTreeMap::new();
        for (&index, assigned) in tags {
            let node = outline.nodes.get(index).ok_or_else(|| {
                AssignmentError::Invalid(format!(
                    "tag assignment refers to missing node index {index}"
                ))
            })?;
            if !assigned.is_empty() {
                visibility.insert(
                    index,
                    schema.visibility_from(&node.type_tag, assigned).value,
                );
            }
        }
        let mut defaults = Self {
            schema,
            children: BTreeMap::new(),
            visibility,
        };
        if !schema.has_child_defaults() {
            return Ok(defaults);
        }
        let mut direct = BTreeMap::<&str, Vec<usize>>::new();
        for (index, node) in outline.nodes.iter().enumerate() {
            if let Some(parent) = outline::parent_path(&node.path) {
                direct.entry(parent).or_default().push(index);
            }
        }
        let assigned = |index: usize| tags.get(&index).map_or(&[][..], Vec::as_slice);
        for (parent, node) in outline.nodes.iter().enumerate() {
            let Some(indices) = direct.remove(node.path.as_str()) else {
                continue;
            };
            let Ok(rules) = schema.named_defaults(&node.type_tag, assigned(parent)) else {
                continue;
            };
            if rules.is_empty() {
                continue;
            }
            for (name, children) in outline.named_children(parent, indices) {
                for child in children {
                    let ty = &outline.nodes[child].type_tag;
                    let values = rules.for_child(schema, name, ty, assigned(child));
                    if let Some(values) = values {
                        defaults.children.insert(child, values);
                    }
                }
            }
        }
        Ok(defaults)
    }

    pub(in crate::tags) fn contributions(&self, node: usize) -> Option<&ChildContributions> {
        self.children.get(&node)
    }

    pub fn child_default(&self, node: usize, key: &str) -> Option<&ChildDefault> {
        self.contributions(node)?.get(key)
    }

    pub fn value(&self, node: usize, key: &str) -> Option<&str> {
        self.contributions(node)?.text(key)
    }

    pub fn show_when_empty(&self, node: usize, type_tag: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removed_child_assignments_fail_without_indexing_past_the_outline() {
        let schema = TagDefinitions::default();
        let outline = Outline::build("test", "notes", b"", &[]);
        let mut tags = BTreeMap::from([(0, vec!["system.node".into()])]);
        assert!(Defaults::resolve(&schema, &outline, &tags).is_ok());
        tags.insert(1, vec!["system.node".into()]);
        assert!(
            matches!(Defaults::resolve(&schema, &outline, &tags), Err(AssignmentError::Invalid(reason)) if reason.contains("index 1"))
        );
    }
}
