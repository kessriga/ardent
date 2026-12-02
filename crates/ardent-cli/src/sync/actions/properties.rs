use std::io;
use std::ops::Range;

use ardent_core::outline::{Node, Outline};
use ardent_format::SourceRows;

use ardent_core::actions::{AvailableActions, Created, PropertyAction, PropertyEdit};
use ardent_core::{outline, structure};
use ardent_format::MAX_SOURCE_BYTES;

use super::{Project, Selection, refresh_after_edit, source_insertion, views};

struct Granted {
    owner: usize,
    target: usize,
    edit: PropertyEdit,
}

impl Selection {
    fn property_grants(&mut self, project: &Project) -> io::Result<Vec<Granted>> {
        let Some(selected) = self.index else {
            return Ok(Vec::new());
        };
        self.definitions
            .extend_format_metadata(self.plugin.tag_definitions().map_err(io::Error::other)?);
        let nodes = &self.outline.nodes;
        let parent = outline::parent_path(&nodes[selected].path)
            .and_then(|path| nodes.iter().position(|node| node.path == path));
        let mut grants = Vec::new();
        for owner in [Some(selected), parent].into_iter().flatten() {
            for edit in self
                .plugin
                .property_edits(&self.bytes, owner)
                .map_err(io::Error::other)?
            {
                let key = format!("{}.{}", edit.target_type, edit.property);
                let mut candidates = nodes.iter().enumerate().filter(|(index, n)| {
                    self.definitions.is_format_member(&n.type_tag, &key)
                        && (*index == owner
                            || outline::parent_path(&n.path) == Some(&nodes[owner].path))
                        && (*index == selected || owner == selected)
                        && n.range.start <= edit.range.start
                        && edit.range.end <= n.range.end
                });
                if let Some((target, _)) = candidates.next() {
                    let node = &nodes[target];
                    if !self
                        .definitions
                        .grants_property(&node.type_tag, &[], &key)
                        .map_err(io::Error::other)?
                    {
                        let tags = views::discovered_tags(
                            &project.root.join(ardent_core::layout::ARDENT_DIR),
                            &self.file,
                            &self.outline,
                            node,
                            &self.bytes,
                            &self.definitions,
                        )?;
                        if !self
                            .definitions
                            .grants_property(&node.type_tag, &tags, &key)
                            .map_err(io::Error::other)?
                        {
                            continue;
                        }
                    }
                    if candidates.next().is_some()
                        || grants.iter().any(|g: &Granted| {
                            g.target == target && g.edit.property == edit.property
                        })
                    {
                        return Err(io::Error::other("ambiguous property edit"));
                    }
                    grants.push(Granted {
                        owner,
                        target,
                        edit,
                    });
                }
            }
        }
        Ok(grants)
    }
}

impl Project {
    pub(crate) fn discover_properties(
        &self,
        path: &str,
        revision: Option<&str>,
    ) -> io::Result<Vec<PropertyAction>> {
        let mut selection = self.select(path, revision, None)?;
        selection.property_actions(self)
    }

    pub(crate) fn available_actions(
        &self,
        path: &str,
        revision: Option<&str>,
        active: Option<&dyn Fn() -> bool>,
    ) -> io::Result<AvailableActions> {
        let mut selection = self.select(path, revision, active)?;
        let revision = super::action_revision(
            &selection.plugin,
            &structure::content_hash(&selection.bytes),
        );
        let set = selection.property_actions(self)?;
        Ok(AvailableActions {
            revision,
            set,
            create: selection.signatures,
        })
    }
}

impl Selection {
    fn property_actions(&mut self, project: &Project) -> io::Result<Vec<PropertyAction>> {
        Ok(self
            .property_grants(project)?
            .into_iter()
            .map(|g| PropertyAction {
                node_path: self.outline.nodes[g.target].path.clone(),
                property: g.edit.property,
                constraint: g.edit.constraint,
            })
            .collect())
    }
}

impl Project {
    pub(crate) fn set_at(
        &self,
        path: &str,
        revision: Option<&str>,
        property: &str,
        value: &str,
    ) -> io::Result<(Created, String)> {
        let mut selection = self.select(path, revision, None)?;
        let grant = selection
            .property_grants(self)?
            .into_iter()
            .find(|g| Some(g.target) == selection.index && g.edit.property == property)
            .ok_or_else(|| {
                io::Error::other(format!("set {property} is not permitted on {path}"))
            })?;
        let (range, replacement) = selection
            .plugin
            .prepare_property(&selection.bytes, grant.owner, property, value)
            .map_err(io::Error::other)?;
        if range != grant.edit.range
            || selection.bytes.get(range.clone()).is_none()
            || (selection.bytes.len() - range.len()).saturating_add(replacement.len())
                > MAX_SOURCE_BYTES
        {
            return Err(io::Error::other(
                "property edit exceeds its permitted source range",
            ));
        }
        let key = format!("{}.{property}", grant.edit.target_type);
        let before = selection
            .plugin
            .source_properties(&selection.bytes, &selection.outline)
            .map_err(io::Error::other)?;
        let current = property_value(&before, grant.target, &key);
        let original = &selection.bytes[range.clone()];
        if !matches_property_edit(original, current, &replacement, value.as_bytes()) {
            return Err(io::Error::other(
                "edit would change bytes outside the property value or its delimiter",
            ));
        }
        let inserted = range.start..range.start + replacement.len();
        let mut candidate = selection.bytes.clone();
        candidate.splice(range.clone(), replacement);
        let outline = selection
            .plugin
            .outline(&selection.file, &candidate)
            .map_err(io::Error::other)?;
        check_structure(
            &selection.outline,
            &selection.bytes,
            range,
            &outline,
            &candidate,
            inserted,
            path,
        )?;
        let index = outline
            .nodes
            .iter()
            .position(|n| {
                n.path == path && n.type_tag == selection.outline.nodes[grant.target].type_tag
            })
            .ok_or_else(|| io::Error::other("property edit changed the target node"))?;
        let rows = selection
            .plugin
            .source_properties(&candidate, &outline)
            .map_err(io::Error::other)?;
        if property_value(&rows, index, &key) != Some(value) {
            return Err(io::Error::other(
                "edit did not produce the requested source property",
            ));
        }
        source_insertion::publish(&self.root, &selection.file, &selection.bytes, &candidate)?;
        let refresh_error = refresh_after_edit(self, &selection.file, selection.lock)
            .err()
            .map(|e| e.to_string());
        Ok((
            Created {
                node_path: path.to_owned(),
                refresh_error,
            },
            super::action_revision(&selection.plugin, &structure::content_hash(&candidate)),
        ))
    }
}

fn matches_property_edit(
    original: &[u8],
    current: Option<&str>,
    replacement: &[u8],
    value: &[u8],
) -> bool {
    if let Some(current) = current {
        return original == current.as_bytes()
            && (replacement == value || replacement.strip_suffix(b" ") == Some(value));
    }
    // Missing values can introduce a separator or return arrow. Every other byte must come from the request.
    let payload = replacement.strip_prefix(b" -> ").unwrap_or(replacement);
    original.is_empty() && (payload == value || payload.strip_suffix(b" ") == Some(value))
}

fn property_value<'a>(rows: &'a SourceRows, index: usize, key: &str) -> Option<&'a str> {
    rows.properties
        .get(&index)?
        .iter()
        .enumerate()
        .find(|(row, _)| {
            rows.declarations
                .get(&(index, *row))
                .is_some_and(|s| s == key)
        })
        .map(|(_, property)| property.value.as_str())
}

fn check_structure(
    before: &Outline,
    old: &[u8],
    removed: Range<usize>,
    after: &Outline,
    new: &[u8],
    added: Range<usize>,
    path: &str,
) -> io::Result<()> {
    let mut ancestors = std::collections::BTreeSet::new();
    let mut ancestor = Some(path);
    while let Some(node) = ancestor {
        ancestors.insert(node);
        ancestor = outline::parent_path(node);
    }
    // Types may themselves contain outlined items, for example a const inside an array length.
    fn outside<'a>(
        outline: &'a Outline,
        path: &str,
        span: Range<usize>,
    ) -> impl Iterator<Item = &'a Node> {
        let mut contained = std::collections::BTreeSet::new();
        for node in &outline.nodes {
            if node
                .path
                .strip_prefix(path)
                .is_some_and(|s| s.starts_with('/'))
                && ((!node.range.is_empty()
                    && span.start <= node.range.start
                    && node.range.end <= span.end)
                    || outline::parent_path(&node.path).is_some_and(|p| contained.contains(p)))
            {
                contained.insert(node.path.as_str());
            }
        }
        outline
            .nodes
            .iter()
            .filter(move |node| !contained.contains(node.path.as_str()))
    }
    let mut previous = outside(before, path, removed);
    let mut current = outside(after, path, added);
    loop {
        match (previous.next(), current.next()) {
            (None, None) => return Ok(()),
            (Some(a), Some(b))
                if a.path == b.path
                    && a.type_tag == b.type_tag
                    && (ancestors.contains(a.path.as_str())
                        || old.get(a.range.clone()) == new.get(b.range.clone())) => {}
            _ => {
                return Err(io::Error::other(
                    "property edit changed another outline node",
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_property_accepts_its_delimiter_but_no_other_tokens() {
        assert!(matches_property_edit(
            b"",
            None,
            b"pub(crate) ",
            b"pub(crate)"
        ));
        assert!(matches_property_edit(b"", None, b" -> u32", b"u32"));
        assert!(!matches_property_edit(b"", None, b"pub async ", b"pub"));
        assert!(!matches_property_edit(
            b"",
            None,
            b" -> u32 /* other */",
            b"u32"
        ));
        assert!(!matches_property_edit(b"old", None, b" -> u32", b"u32"));
        assert!(!matches_property_edit(
            b"u8",
            Some("u8"),
            b" -> u32",
            b"u32"
        ));
    }
}
