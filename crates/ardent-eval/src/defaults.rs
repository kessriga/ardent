use std::collections::BTreeMap;

use ardent_core::outline::{self, Outline};
use ardent_core::tags::{AssignmentError, TagDefinitions, ValueType};
use ardent_core::view::{FieldValue, Fields};

#[derive(Clone, Debug)]
pub struct ChildDefault {
    pub owner: String,
    /// An empty Tag or Reference selection masks the prototype.
    pub value: Option<FieldValue>,
}

/// Defaults resolved on actual children of the tags present in this outline.
pub struct Defaults<'a> {
    pub schema: &'a TagDefinitions,
    children: BTreeMap<usize, BTreeMap<String, (String, ChildDefault)>>,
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
            let mut sources = BTreeMap::<String, BTreeMap<String, String>>::new();
            let Ok(rules) = schema.child_defaults_with_sources(
                &node.type_tag,
                assigned(parent),
                |child, key, owner| {
                    sources
                        .entry(child.into())
                        .or_default()
                        .insert(key.into(), owner.into());
                },
            ) else {
                continue;
            };
            if rules.is_empty() {
                continue;
            }
            for (name, children) in outline.named_children(parent, indices) {
                let Some(fields) = rules.get(name) else {
                    continue;
                };
                let Some(owners) = sources.get(name) else {
                    continue;
                };
                for child in children {
                    defaults.apply(
                        child,
                        &outline.nodes[child].type_tag,
                        assigned(child),
                        fields,
                        owners,
                    );
                }
            }
        }
        Ok(defaults)
    }

    fn apply(
        &mut self,
        node: usize,
        type_tag: &str,
        tags: &[String],
        fields: &Fields,
        owners: &BTreeMap<String, String>,
    ) {
        for (key, value) in fields {
            if let Ok(Some((kind, _))) = self.schema.writable_child_property(type_tag, tags, key)
                && let Some(text) = kind.display_child_default(value)
                && let Some(owner) = owners.get(key)
            {
                let cleared =
                    text.is_empty() && matches!(kind, ValueType::Tag | ValueType::Reference);
                let default = ChildDefault {
                    owner: owner.clone(),
                    value: (!cleared).then(|| value.clone()),
                };
                self.children
                    .entry(node)
                    .or_default()
                    .insert(key.clone(), (text, default));
            }
        }
    }

    pub fn child_default(&self, node: usize, key: &str) -> Option<&ChildDefault> {
        Some(&self.children.get(&node)?.get(key)?.1)
    }

    pub fn value(&self, node: usize, key: &str) -> Option<&str> {
        Some(&self.children.get(&node)?.get(key)?.0)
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
