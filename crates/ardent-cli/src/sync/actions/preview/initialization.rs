use std::collections::{BTreeMap, BTreeSet};
use std::io;

use ardent_core::actions::{CreationInputs, DraftNode, DraftProperty};
use ardent_core::outline::{self, Node, Outline};
use ardent_core::tags::TagDefinitions;
use ardent_format::{FormatPlugin, SourceRows};

use super::super::properties;

pub(super) struct ScannedCreation<'a> {
    format: &'a FormatPlugin,
    rows: &'a SourceRows,
    root: &'a Node,
    children: BTreeMap<(&'a str, &'a str), Vec<&'a Node>>,
    source_indices: BTreeMap<&'a str, usize>,
}

impl<'a> ScannedCreation<'a> {
    pub(super) fn new(
        format: &'a FormatPlugin,
        source: &'a Outline,
        rows: &'a SourceRows,
        result: &str,
    ) -> io::Result<Self> {
        let root = source
            .nodes
            .iter()
            .find(|node| node.path == result)
            .ok_or_else(stale)?;
        let mut children = BTreeMap::<_, Vec<_>>::new();
        let mut source_indices = BTreeMap::new();
        let prefix = format!("{result}/");
        for (index, node) in source.nodes.iter().enumerate() {
            if node.path == result || node.path.starts_with(&prefix) {
                source_indices.insert(node.path.as_str(), index);
                if let Some(parent) = outline::parent_path(&node.path) {
                    children
                        .entry((parent, node.type_tag.as_str()))
                        .or_default()
                        .push(node);
                }
            }
        }
        Ok(Self {
            format,
            rows,
            root,
            children,
            source_indices,
        })
    }

    fn read(&self, actual: &'a Node, key: &str) -> Option<&'a str> {
        self.source_indices
            .get(actual.path.as_str())
            .and_then(|&index| properties::property_value(self.rows, index, key))
            .or_else(|| (key == "system.root.name").then(|| actual.name()))
    }

    fn owner(&self, owners: &BTreeMap<&str, &'a Node>, node: &DraftNode) -> Option<&'a Node> {
        if node.owner == "." {
            return (self.root.type_tag == node.node_type).then_some(self.root);
        }
        let (parent, role) = node
            .owner
            .rsplit_once('/')
            .unwrap_or((".", node.owner.as_str()));
        let candidates = self
            .children
            .get(&(owners.get(parent)?.path.as_str(), node.node_type.as_str()))?;
        if let [only] = candidates.as_slice() {
            return Some(*only);
        }
        let mut matches = candidates.iter().copied().filter(|n| n.name() == role);
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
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

    pub(super) fn verify(
        &self,
        inputs: &CreationInputs<'_>,
        definitions: &TagDefinitions,
    ) -> io::Result<()> {
        let mut owners = BTreeMap::new();
        let mut resolved = BTreeSet::new();
        let mut nodes: Vec<_> = inputs.signature().nodes.iter().collect();
        nodes.sort_by_key(|n| (n.owner != ".", n.owner.matches('/').count()));
        for node in nodes {
            let actual = self.owner(&owners, node).ok_or_else(|| {
                io::Error::other(format!(
                    "Cannot identify format output {} of type {}",
                    node.owner, node.node_type
                ))
            })?;
            if !resolved.insert(&actual.path) {
                return Err(io::Error::other(format!(
                    "Multiple format outputs resolve to {}",
                    actual.path
                )));
            }
            for key in &node.supplied {
                if !definitions
                    .property_definition(key)
                    .is_some_and(|definition| {
                        self.read(actual, key)
                            .is_some_and(|text| definition.parse(text).is_some())
                    })
                {
                    return Err(io::Error::other(format!(
                        "Creation did not supply a valid {key} on {}",
                        node.owner
                    )));
                }
            }
            owners.insert(node.owner.as_str(), actual);
        }
        for (field, expected) in inputs.written() {
            self.verify_written(
                owners.get(field.owner.as_str()).ok_or_else(stale)?,
                field,
                expected,
            )?;
        }
        Ok(())
    }
}

pub(super) fn stale() -> io::Error {
    io::Error::other(
        "Initialization belongs to a different preview. Preview the selected action again.",
    )
}
