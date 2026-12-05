use std::collections::{BTreeMap, BTreeSet};
use std::io;

use ardent_core::actions::{CreateSignature, DraftNode, DraftProperty, PropertyBinding};
use ardent_core::outline::{self, Node, Outline};
use ardent_core::tags::{self, TagDefinitions};
use ardent_core::view::FieldValue;
use ardent_format::SourceRows;

use super::super::properties;

pub(super) struct ScannedCreation<'a> {
    outline: &'a Outline,
    rows: &'a SourceRows,
    definitions: &'a TagDefinitions,
    source_indices: BTreeMap<&'a str, usize>,
}

impl<'a> ScannedCreation<'a> {
    pub(super) fn new(
        source: &'a Outline,
        composed: Option<&'a Outline>,
        rows: &'a SourceRows,
        definitions: &'a TagDefinitions,
    ) -> Self {
        Self {
            outline: composed.unwrap_or(source),
            rows,
            definitions,
            source_indices: source
                .nodes
                .iter()
                .enumerate()
                .map(|(i, n)| (n.path.as_str(), i))
                .collect(),
        }
    }

    fn read(&self, actual: &'a Node, key: &str) -> Option<&'a str> {
        self.source_indices
            .get(actual.path.as_str())
            .and_then(|&index| properties::property_value(self.rows, index, key))
            .or_else(|| (key == "root.name").then(|| actual.name()))
    }

    fn child(&self, parent: &Node, parent_type: &str, role: &str, ty: &str) -> Option<&'a Node> {
        let candidates = self.outline.nodes.iter().filter(|n| {
            outline::parent_path(&n.path) == Some(&parent.path)
                && if n.source_range().is_none() {
                    tags::draft_owner_component(n.name()) == role
                        && self.definitions.declared_child_type(parent_type, n.name()) == Some(ty)
                } else {
                    n.type_tag == ty
                }
        });
        let mut by_type = candidates.clone();
        let first = by_type.next()?;
        if by_type.next().is_none() {
            return Some(first);
        }
        let mut by_role = candidates.filter(|n| tags::draft_owner_component(n.name()) == role);
        match (by_role.next(), by_role.next()) {
            (Some(node), None) => Some(node),
            _ => None,
        }
    }

    fn owners<'d>(
        &self,
        signature: &'d CreateSignature,
        result: &str,
    ) -> io::Result<BTreeMap<&'d str, (&'a Node, &'d str)>> {
        let mut resolved = BTreeSet::new();
        let mut owners = BTreeMap::<&str, (&Node, &str)>::new();
        let mut nodes: Vec<_> = signature.nodes.iter().collect();
        nodes.sort_by_key(|n| {
            if n.owner == "." {
                0
            } else {
                1 + n.owner.matches('/').count()
            }
        });
        for node in nodes {
            let actual = if node.owner == "." {
                self.outline
                    .nodes
                    .iter()
                    .find(|n| n.path == result && n.type_tag == node.node_type)
            } else {
                let (parent, role) = node
                    .owner
                    .rsplit_once('/')
                    .unwrap_or((".", node.owner.as_str()));
                owners
                    .get(parent)
                    .and_then(|(p, ty)| self.child(p, ty, role, &node.node_type))
            }
            .ok_or_else(|| {
                io::Error::other(format!(
                    "Cannot identify draft owner {} of type {} in the created subtree",
                    node.owner, node.node_type
                ))
            })?;
            if !resolved.insert(&actual.path) {
                return Err(io::Error::other(format!(
                    "Multiple draft owners resolve to {}",
                    actual.path
                )));
            }
            self.verify_supplied(actual, node)?;
            owners.insert(&node.owner, (actual, &node.node_type));
        }
        Ok(owners)
    }

    fn verify_supplied(&self, actual: &'a Node, node: &DraftNode) -> io::Result<()> {
        for key in &node.supplied {
            let valid = self
                .definitions
                .property_definition(key)
                .is_some_and(|definition| {
                    self.read(actual, key).is_some_and(|text| {
                        (!definition.required || !text.is_empty())
                            && definition.parse(text).is_some()
                    })
                });
            if !valid {
                return Err(io::Error::other(format!(
                    "Creation did not supply a valid {key} on {}",
                    node.owner
                )));
            }
        }
        Ok(())
    }

    fn verify_written(
        &self,
        actual: &'a Node,
        field: &DraftProperty,
        expected: &str,
    ) -> io::Result<()> {
        let written = self.read(actual, &field.declaration);
        if written == Some(expected)
            || matches!(
                field.declaration.as_str(),
                "markdown.code.code" | "markdown.front_matter.text"
            ) && written.is_some_and(|value| value == expected.replace("\r\n", "\n"))
        {
            return Ok(());
        }
        Err(io::Error::other(format!(
            "Creation did not produce the requested {} on {}",
            field.declaration, field.owner
        )))
    }

    /// Match the resolved properties to actual owners and prepare the values the tag view must store.
    pub(super) fn verify(
        &self,
        signature: &CreateSignature,
        bindings: &[PropertyBinding],
        result: &str,
    ) -> io::Result<Vec<(String, String, FieldValue)>> {
        let owners = self.owners(signature, result)?;
        let bindings: BTreeMap<_, _> = bindings
            .iter()
            .map(|b| ((b.owner.as_str(), b.declaration.as_str()), b.value.as_str()))
            .collect();
        let mut stored = Vec::new();
        for field in &signature.properties {
            let (actual, _) = owners.get(field.owner.as_str()).ok_or_else(|| {
                io::Error::other(format!("Unknown property owner {}", field.owner))
            })?;
            let expected = bindings
                .get(&(field.owner.as_str(), field.declaration.as_str()))
                .copied()
                .or(field.default_value.as_deref());
            if field.stored {
                let value = expected
                    .and_then(|text| {
                        field
                            .value_type
                            .parse_allowed(text, field.allowed_values.as_deref())
                    })
                    .ok_or_else(|| {
                        io::Error::other(format!(
                            "Missing or invalid stored {} on {}",
                            field.declaration, field.owner
                        ))
                    })?;
                stored.push((actual.path.clone(), field.declaration.clone(), value));
            } else if let Some(expected) = expected {
                self.verify_written(actual, field, expected)?;
            }
        }
        Ok(stored)
    }
}
