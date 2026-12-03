use std::collections::BTreeSet;
use std::io;
use std::ops::Range;

use ardent_core::outline::{Node, Outline};
use ardent_core::properties::EditTarget;
use ardent_core::tags::TagDefinitions;
use ardent_format::SourceRows;

use ardent_core::actions::{AvailableActions, Created, PropertyAction, PropertyEdit};
use ardent_core::{outline, structure};
use ardent_format::MAX_SOURCE_BYTES;

use super::{Project, Selection, refresh_after_edit, source_insertion, views};

pub(crate) struct Granted {
    owner: usize,
    pub(crate) target: usize,
    pub(crate) edit: PropertyEdit,
    ambiguous_target: bool,
}

/// Resolve the component's edits against the owner's relevant direct children and their current grants.
pub(crate) fn owner_grants<'a>(
    owner: usize,
    edits: impl IntoIterator<Item = PropertyEdit>,
    candidates: impl Iterator<Item = (usize, &'a Node)> + Clone,
    definitions: &TagDefinitions,
    mut assigned: impl FnMut(usize, &Node) -> io::Result<Vec<String>>,
) -> io::Result<Vec<Granted>> {
    let mut grants = Vec::new();
    for edit in edits {
        let key = format!("{}.{}", edit.target_type, edit.property);
        let mut matched = candidates.clone().filter(|(_, node)| {
            definitions.is_format_member(&node.type_tag, &key)
                && node.range.start <= edit.range.start
                && edit.range.end <= node.range.end
        });
        let Some((target, node)) = matched.next() else {
            continue;
        };
        if !definitions
            .grants_property(&node.type_tag, &[], &key)
            .map_err(io::Error::other)?
            && !definitions
                .grants_property(&node.type_tag, &assigned(target, node)?, &key)
                .map_err(io::Error::other)?
        {
            continue;
        }
        let ambiguous_target = matched.next().is_some();
        grants.push(Granted {
            owner,
            target,
            edit,
            ambiguous_target,
        });
    }
    Ok(grants)
}

pub(crate) fn unambiguous(grants: &[Granted]) -> bool {
    let mut locals = std::collections::BTreeSet::new();
    grants.iter().all(|grant| {
        !grant.ambiguous_target && locals.insert((grant.target, grant.edit.property.as_str()))
    })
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
            let edits = self
                .plugin
                .property_edits(&self.bytes, owner)
                .map_err(io::Error::other)?;
            let candidates = nodes.iter().enumerate().filter(|(index, n)| {
                (*index == owner || outline::parent_path(&n.path) == Some(&nodes[owner].path))
                    && (*index == selected || owner == selected)
            });
            grants.extend(owner_grants(
                owner,
                edits,
                candidates,
                &self.definitions,
                |_, node| {
                    views::discovered_tags(
                        &project.root.join(ardent_core::layout::ARDENT_DIR),
                        &self.file,
                        &self.outline,
                        node,
                        &self.bytes,
                        &self.definitions,
                    )
                },
            )?);
        }
        if !unambiguous(&grants) {
            return Err(io::Error::other("ambiguous property edit"));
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
        let grants = selection.property_grants(self)?;
        Ok(selection.property_actions(grants))
    }

    pub(crate) fn available_actions(
        &self,
        path: &str,
        revision: Option<&str>,
        active: Option<&dyn Fn() -> bool>,
    ) -> io::Result<AvailableActions> {
        Ok(self.review_actions(path, revision, active, None)?.0)
    }

    pub(crate) fn review_actions(
        &self,
        path: &str,
        revision: Option<&str>,
        active: Option<&dyn Fn() -> bool>,
        property: Option<&str>,
    ) -> io::Result<(AvailableActions, BTreeSet<String>)> {
        let mut selection = self.select(path, revision, active)?;
        let revision = super::action_revision(
            &selection.plugin,
            &structure::content_hash(&selection.bytes),
        );
        let grants = selection.property_grants(self)?;
        let displaced = property
            .and_then(|name| {
                grants
                    .iter()
                    .find(|g| Some(g.target) == selection.index && g.edit.property == name)
            })
            .map(|grant| displaced_paths(&selection.outline, path, &grant.edit.range))
            .unwrap_or_default();
        let set = selection.property_actions(grants);
        Ok((
            AvailableActions {
                revision,
                set,
                node_edits: selection.node_action_offers()?,
                create: selection.signatures,
            },
            displaced,
        ))
    }
}

impl Selection {
    fn property_actions(&self, grants: Vec<Granted>) -> Vec<PropertyAction> {
        grants
            .into_iter()
            .map(|g| PropertyAction {
                node_path: self.outline.nodes[g.target].path.clone(),
                property: g.edit.property,
                constraint: g.edit.constraint,
            })
            .collect()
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
        self.set_with_displaced(path, revision, property, value)
            .map(|(changed, revision, _)| (changed, revision))
    }

    pub(crate) fn set_with_displaced(
        &self,
        path: &str,
        revision: Option<&str>,
        property: &str,
        value: &str,
    ) -> io::Result<(Created, String, BTreeSet<String>)> {
        let selection = self.select(path, revision, None)?;
        self.apply_set(selection, path, property, value, None)
    }

    pub(crate) fn set_source_field(
        &self,
        target: &EditTarget,
        revision: &str,
        value: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Created> {
        let lock = crate::sync::edit_lock(&self.root.join(ardent_core::layout::ARDENT_DIR), active)
            .map_err(|error| io::Error::other(error.to_string()))?;
        let selection = self.select_locked(&target.node, Some(revision), None, lock)?;
        self.apply_set(
            selection,
            &target.node,
            &target.field,
            value,
            Some((&target.row_name, active)),
        )
        .map(|(created, _, _)| created)
    }

    fn apply_set(
        &self,
        mut selection: Selection,
        path: &str,
        property: &str,
        value: &str,
        draft: Option<(&str, &dyn Fn() -> bool)>,
    ) -> io::Result<(Created, String, BTreeSet<String>)> {
        let grant = selection
            .property_grants(self)?
            .into_iter()
            .find(|g| Some(g.target) == selection.index && g.edit.property == property)
            .ok_or_else(|| {
                io::Error::other(format!("set {property} is not permitted on {path}"))
            })?;
        let key = format!("{}.{property}", grant.edit.target_type);
        if draft.is_some_and(|(saved, _)| saved != key) {
            return Err(io::Error::other(
                "The property declaration changed. Reopen it before editing.",
            ));
        }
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
        let displaced = check_structure(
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
        if draft.is_some_and(|(_, active)| !active()) {
            return Err(io::Error::other("Source edit cancelled"));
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
            displaced,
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

// A type may contain outlined declarations, such as a function inside a const expression.
fn displaced_paths(outline: &Outline, path: &str, span: &Range<usize>) -> BTreeSet<String> {
    let mut contained = BTreeSet::new();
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
            contained.insert(node.path.clone());
        }
    }
    contained
}

fn check_structure(
    before: &Outline,
    old: &[u8],
    removed: Range<usize>,
    after: &Outline,
    new: &[u8],
    added: Range<usize>,
    path: &str,
) -> io::Result<BTreeSet<String>> {
    let mut ancestors = std::collections::BTreeSet::new();
    let mut ancestor = Some(path);
    while let Some(node) = ancestor {
        ancestors.insert(node);
        ancestor = outline::parent_path(node);
    }
    let removed_paths = displaced_paths(before, path, &removed);
    let added_paths = displaced_paths(after, path, &added);
    let mut previous = before
        .nodes
        .iter()
        .filter(|n| !removed_paths.contains(&n.path));
    let mut current = after
        .nodes
        .iter()
        .filter(|n| !added_paths.contains(&n.path));
    loop {
        match (previous.next(), current.next()) {
            (None, None) => return Ok(removed_paths),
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
