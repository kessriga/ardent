use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use crate::sync::views::Defaults;
use ardent_core::actions::{
    CreateSignature, DraftNode, DraftProperty, PreviewRequest, PropertyBinding,
};
use ardent_core::outline::{self, Node, Outline};
use ardent_core::tags::{self, TagDefinitions};
use ardent_core::{structure, view::FieldValue};
use ardent_format::{FormatPlugin, SourceRows};

use super::super::{discovery, properties};

pub(super) struct ScannedCreation<'a> {
    format: &'a FormatPlugin,
    outline: &'a Outline,
    rows: &'a SourceRows,
    definitions: &'a TagDefinitions,
    source_indices: BTreeMap<&'a str, usize>,
}

impl<'a> ScannedCreation<'a> {
    pub(super) fn new(
        format: &'a FormatPlugin,
        source: &'a Outline,
        composed: Option<&'a Outline>,
        rows: &'a SourceRows,
        definitions: &'a TagDefinitions,
    ) -> Self {
        Self {
            format,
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
            .or_else(|| (key == "system.root.name").then(|| actual.name()))
    }

    fn child(&self, parent: &Node, parent_type: &str, role: &str, ty: &str) -> Option<&'a Node> {
        let nodes = &self.outline.nodes;
        let direct = nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| outline::parent_path(&n.path) == Some(&parent.path));
        if ty == tags::NODE {
            let parent_index = nodes.iter().position(|n| n.path == parent.path)?;
            let named = self
                .outline
                .named_children(parent_index, direct.map(|(i, _)| i));
            let (_, matches) = named
                .into_iter()
                .find(|(name, _)| tags::draft_owner_component(name) == role)?;
            return matches.first().map(|&i| &nodes[i]);
        }
        let candidates = direct.map(|(_, n)| n).filter(|n| {
            if n.source_range().is_none() {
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
            // An untyped named requirement may describe the same child as a format binding.
            if node.node_type != tags::NODE && !resolved.insert(&actual.path) {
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
                .property_for(&actual.type_tag, &[], key)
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
        let markdown = |id: &str, local: &str| {
            super::super::bundled_declaration(self.format, id, "markdown", local)
        };
        let normalizes_newlines = markdown(&field.declaration, "code.code")
            || (markdown(&actual.type_tag, "front_matter")
                && (field.declaration == "system.node.content"
                    || markdown(&field.declaration, "front_matter.text")));
        if written == Some(expected)
            || normalizes_newlines
                && written.is_some_and(|value| value == expected.replace("\r\n", "\n"))
        {
            return Ok(());
        }
        Err(io::Error::other(format!(
            "Creation did not produce the requested {} on {}",
            field.declaration, field.owner
        )))
    }

    /// Bind source inputs and discover stored requirements on every node that the candidate actually adds.
    pub(super) fn properties(
        &self,
        signature: &CreateSignature,
        bindings: &[PropertyBinding],
        result: &str,
        defaults: &Defaults<'_>,
    ) -> io::Result<ResolvedFields> {
        let owners = self.owners(signature, result)?;
        for field in signature.properties.iter().filter(|p| !p.stored) {
            let expected = bindings
                .iter()
                .find(|b| b.owner == field.owner && b.declaration == field.declaration)
                .map(|b| b.value.as_str())
                .or(field.default_value.as_deref());
            if let Some(expected) = expected {
                self.verify_written(owners[field.owner.as_str()].0, field, expected)?;
            }
        }
        let mut declared = BTreeMap::new();
        for (&owner, &(node, ty)) in &owners {
            if ty == tags::NODE {
                declared
                    .entry(node.path.as_str())
                    .or_insert((owner, node.type_tag.as_str()));
            } else {
                declared.insert(node.path.as_str(), (owner, ty));
            }
        }
        let prefix = format!("{result}/");
        let mut properties = Vec::new();
        let mut paths = BTreeMap::new();
        let mut types = BTreeSet::new();
        for (index, actual) in self.outline.nodes.iter().enumerate() {
            let (owner, ty) = if let Some(&(owner, ty)) = declared.get(actual.path.as_str()) {
                (owner.to_owned(), ty)
            } else if let Some(relative) = actual.path.strip_prefix(&prefix) {
                // A format can choose any owner spelling. Reserve a distinct identity for this scanned path.
                let mut owner = relative.to_owned();
                while owners.contains_key(owner.as_str()) || paths.contains_key(&owner) {
                    owner.insert(0, '@');
                }
                (owner, actual.type_tag.as_str())
            } else {
                continue;
            };
            if paths.len() >= tags::MAX_DRAFT_NODES {
                return Err(io::Error::other("creation exceeds the draft node limit"));
            }
            properties.extend(
                self.definitions
                    .scanned_creation_fields(
                        ty,
                        &owner,
                        |key| self.read(actual, key),
                        |key| defaults.value(index, key),
                    )
                    .map_err(io::Error::other)?,
            );
            types.insert(ty);
            paths.insert(owner, actual.path.clone());
        }
        // Keep advertised slots in the order that discovery and positional callers already use.
        let order: BTreeMap<_, _> = signature
            .properties
            .iter()
            .enumerate()
            .map(|(i, f)| ((f.owner.as_str(), f.declaration.as_str()), i))
            .collect();
        properties.sort_by_key(|f| {
            order
                .get(&(f.owner.as_str(), f.declaration.as_str()))
                .copied()
                .unwrap_or(usize::MAX)
        });
        let rules = self
            .definitions
            .creation_requirements(types.into_iter())
            .map_err(io::Error::other)?;
        Ok(ResolvedFields {
            properties,
            paths,
            rules,
        })
    }
}

pub(super) struct ResolvedFields {
    pub(super) rules: String,
    pub properties: Vec<DraftProperty>,
    pub(super) paths: BTreeMap<String, String>,
}

pub(super) fn stale() -> io::Error {
    io::Error::other(
        "Initialization belongs to a different preview. Preview the selected action again.",
    )
}

impl ResolvedFields {
    pub(super) fn calculations(
        &self,
        defs: &TagDefinitions,
        outline: &Outline,
    ) -> io::Result<Vec<(String, String)>> {
        let mut results = Vec::new();
        for path in self.paths.values() {
            let node = outline
                .nodes
                .iter()
                .find(|node| node.path == *path)
                .ok_or_else(stale)?;
            for key in defs
                .requirements(&node.type_tag, &[])
                .map_err(io::Error::other)?
                .into_keys()
            {
                if defs.derived_property(&node.type_tag, &[], &key)
                    || defs
                        .property_definition(&key)
                        .as_ref()
                        .and_then(|d| defs.custom_formula(d))
                        .is_some()
                {
                    results.push((path.clone(), key));
                }
            }
        }
        Ok(results)
    }

    /// A binding discovered by parsing a value belongs to that particular candidate subtree.
    pub(super) fn scope(
        &self,
        base: &str,
        signature: &CreateSignature,
        values: &[String],
        request: &PreviewRequest,
    ) -> io::Result<String> {
        let discovered = |owner: &str, key: &str| {
            !signature
                .properties
                .iter()
                .any(|p| p.owner == owner && p.declaration == key)
        };
        let scope = if self
            .properties
            .iter()
            .any(|p| discovered(&p.owner, &p.declaration))
        {
            let hash = structure::content_hash(&serde_json::to_vec(&(
                values,
                &self.properties,
                &self.rules,
            ))?);
            format!("{base}.{hash}")
        } else {
            base.into()
        };
        let old = request.scope.as_deref();
        if old.is_some_and(|old| old != base && old != scope)
            || old != Some(scope.as_str())
                && request
                    .initialization
                    .iter()
                    .any(|b| discovered(&b.owner, &b.declaration))
        {
            return Err(stale());
        }
        Ok(scope)
    }

    /// Store only the reader's explicit inputs. Inherited defaults remain live after creation.
    pub(super) fn stored(
        &self,
        root: &Path,
        bindings: &[PropertyBinding],
    ) -> io::Result<Vec<(String, String, FieldValue)>> {
        let mut stored = Vec::new();
        for field in &self.properties {
            if let Some(binding) = bindings
                .iter()
                .find(|b| b.owner == field.owner && b.declaration == field.declaration)
            {
                let value = field
                    .parse_value(&binding.value)
                    .ok_or_else(|| io::Error::other("Invalid stored initialization"))?;
                discovery::validate_value(root, field, &binding.value)?;
                stored.push((
                    self.paths[&field.owner].clone(),
                    field.declaration.clone(),
                    value,
                ));
            }
        }
        Ok(stored)
    }
}
