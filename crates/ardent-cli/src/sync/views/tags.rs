//! Project-owned tag assignments participate in ordinary stored view anchor recovery.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::outline::{self, Outline};
use ardent_core::properties::{EditKind, EditTarget, EditTargets, NodeProperties, Property};
use ardent_core::tags::{
    AssignmentError, DeclarationValue, Members, TAG_VIEW, TagAssignment, TagDefinitions, ValueType,
};
use ardent_core::view::{AnchorIndex, FieldValue, Reference, ViewEntry, ViewFile};
use ardent_format::ValuePlugins;

use super::{Candidates, parse, read_regular, view_path};

pub(super) fn is_tag_file(path: &Path) -> bool {
    path.file_stem().and_then(|name| name.to_str()) == Some(TAG_VIEW)
}

pub(super) fn assignment(
    definitions: &TagDefinitions,
    type_tag: Option<&str>,
    entry: &ViewEntry,
) -> Result<TagAssignment, AssignmentError> {
    definitions.assignment_for_entry(type_tag, entry)
}

pub(super) fn validate(
    candidates: &mut Candidates,
    definitions: &TagDefinitions,
    index: &AnchorIndex<'_>,
    values: &ValuePlugins,
    errors: &mut Vec<String>,
) -> BTreeSet<String> {
    let mut counts = BTreeMap::new();
    for (_, entries) in candidates.iter().filter(|(path, _)| is_tag_file(path)) {
        for candidate in entries {
            let node = &candidate.entry.anchor.link.path;
            if index.node_range(node).is_some() {
                *counts.entry(node.clone()).or_insert(0_u32) += 1;
            }
        }
    }
    for (path, entries) in candidates.iter_mut().filter(|(path, _)| is_tag_file(path)) {
        for candidate in entries {
            let entry = &candidate.entry;
            let node = &entry.anchor.link.path;
            let type_tag = index.node_type(node);
            // An orphan retains values from its missing type. Its own defaults still have a declaration.
            let orphan = type_tag.is_none() && entry.anchor.link.status.is_orphan();
            for (name, member) in entry.properties.iter() {
                let Some(value) = member.explicit_default() else {
                    continue;
                };
                if orphan && let Err(error) = definitions.validate_member(name, member) {
                    candidate.valid = false;
                    errors.push(format!("{node}: {error}"));
                } else if let (ValueType::Plugin(id), DeclarationValue::Text(text)) =
                    (member.declared_type().kind(), value)
                    && let Err(error) = values.parse(id.as_str(), text)
                {
                    candidate.valid = false;
                    errors.push(format!("{node}: {name}.default: {error}"));
                }
            }
            if orphan {
                continue;
            }
            for (key, value) in &entry.fields {
                if let FieldValue::Text(text) = value
                    && let Some(ValueType::Plugin(id)) = definitions
                        .entry_property_definition(entry, key)
                        .and_then(|d| d.kind())
                    && let Err(error) = values.parse(id.as_str(), text)
                {
                    candidate.valid = false;
                    errors.push(format!("{node}: {key}: {error}"));
                }
            }
            if let Err(error) = assignment(definitions, type_tag, entry) {
                candidate.valid = false;
                // Sync already reports the missing package or failed scan that prevents validation.
                if matches!(error, AssignmentError::UnavailableTag(_)) {
                    continue;
                }
                let message = format!("{}: {}: {error}", path.display(), entry.anchor.link.path);
                if !errors.contains(&message) {
                    errors.push(message);
                }
            }
            if counts.get(node).is_some_and(|count| *count > 1) {
                candidate.valid = false;
            }
        }
    }
    let conflicts: BTreeSet<_> = counts
        .into_iter()
        .filter_map(|(node, count)| (count > 1).then_some(node))
        .collect();
    for node in &conflicts {
        let message = duplicate(node);
        if !errors.contains(&message) {
            errors.push(message);
        }
    }
    conflicts
}

pub(super) enum ReferenceOwner {
    Field,
    Default,
    Local(PathBuf),
}

struct ReferenceUse<'a> {
    owner: ReferenceOwner,
    location: String,
    path: &'a str,
    required: Option<&'a str>,
    orphaned: bool,
}

fn orphan_paths(refs: &[Reference]) -> BTreeSet<&str> {
    refs.iter()
        .filter(|r| r.status.is_orphan())
        .map(|r| r.path.as_str())
        .collect()
}

fn reference_uses<'a>(
    candidates: &'a Candidates,
    definitions: &'a TagDefinitions,
    stored: &'a [Reference],
) -> impl Iterator<Item = ReferenceUse<'a>> {
    let orphans = orphan_paths(stored);
    let config = definitions
        .tag_field_references()
        .map(|(owner, key, path, required)| {
            let section = definitions
                .tag_field_section(owner)
                .unwrap_or("tag-definitions");
            (
                ReferenceOwner::Field,
                format!("config.yaml: {section}.{owner}.fields.{key}"),
                path,
                required,
            )
        })
        .chain(
            definitions
                .default_references()
                .map(|(owner, name, path, required)| {
                    (
                        ReferenceOwner::Default,
                        format!("config.yaml: {owner}.properties.{name}.default"),
                        path,
                        required,
                    )
                }),
        )
        .map(move |(owner, location, path, required)| ReferenceUse {
            owner,
            location,
            path,
            required,
            orphaned: orphans.contains(path),
        });
    let local = candidates
        .iter()
        .filter(|(path, _)| is_tag_file(path))
        .flat_map(|(file, entries)| {
            entries
                .iter()
                .filter(|c| c.valid)
                .flat_map(move |candidate| local_references(file, &candidate.entry))
        });
    config.chain(local)
}

fn local_references<'a>(
    file: &'a Path,
    entry: &'a ViewEntry,
) -> impl Iterator<Item = ReferenceUse<'a>> {
    let orphans = orphan_paths(&entry.refs);
    entry
        .properties
        .iter()
        .flat_map(move |(name, member)| {
            member
                .default_references()
                .map(move |path| (name, path, member.target_tag()))
        })
        .map(move |(name, path, required)| ReferenceUse {
            owner: ReferenceOwner::Local(file.to_owned()),
            location: format!("{}: {name}.default", entry.anchor.link.path),
            path,
            required,
            orphaned: orphans.contains(path),
        })
}

/// Check project and node-local references against the reconciled tag assignments.
pub(super) fn validate_references(
    candidates: &Candidates,
    definitions: &TagDefinitions,
    index: &AnchorIndex<'_>,
    stored: &[Reference],
) -> Vec<(ReferenceOwner, String)> {
    let mut references = reference_uses(candidates, definitions, stored).peekable();
    let mut errors = Vec::new();
    if references.peek().is_none() {
        return errors;
    }
    let entries: BTreeMap<_, _> = candidates
        .iter()
        .filter(|(path, _)| is_tag_file(path))
        .flat_map(|(_, entries)| entries)
        .map(|candidate| (candidate.entry.anchor.link.path.as_str(), candidate))
        .collect();
    for ReferenceUse {
        owner,
        location,
        path,
        required,
        orphaned,
    } in references
    {
        let reason = match index.node_type(path) {
            None if orphaned => continue,
            None => {
                // A failed assignment can be the only declaration of this named child.
                let mut ancestors = std::iter::successors(outline::parent_path(path), |parent| {
                    outline::parent_path(parent)
                });
                if ancestors.any(|parent| entries.get(parent).is_some_and(|entry| !entry.valid)) {
                    if matches!(owner, ReferenceOwner::Field) {
                        continue;
                    }
                    "cannot verify the target while its parent has invalid tags".to_owned()
                } else {
                    "target is unavailable".to_owned()
                }
            }
            Some(_)
                if required.is_some()
                    && entries.get(path).is_some_and(|candidate| !candidate.valid) =>
            {
                if matches!(owner, ReferenceOwner::Field) {
                    continue;
                }
                "cannot verify the target while its tags are invalid".to_owned()
            }
            Some(type_tag) => {
                let Some(required) = required else { continue };
                let assigned = entries
                    .get(path)
                    .map_or(&[][..], |candidate| candidate.entry.assigned_tags());
                if definitions.matches_tag(type_tag, assigned, required) {
                    continue;
                }
                format!("target does not carry #{required}")
            }
        };
        errors.push((owner, format!("{location}: @[{path}]: {reason}")));
    }
    errors
}

pub(super) fn duplicate(node: &str) -> String {
    format!("Multiple @tags.yaml entries assign tags to {node}")
}

type TagLabels = BTreeMap<usize, Vec<String>>;
type MemberKeys = BTreeMap<usize, Vec<String>>;

/// Existing entry IDs, keyed by node. An empty ID permits the first entry on an unassigned node.
#[derive(Default)]
pub(crate) struct TagRows {
    pub labels: TagLabels,
    pub authored: TagLabels,
    pub owned_empty: BTreeMap<usize, BTreeSet<String>>,
    pub diagnostics: Vec<String>,
    pub(crate) errors: super::ProviderErrors,
    pub members: MemberKeys,
    pub local: BTreeMap<usize, Members>,
    pub requires: BTreeMap<usize, Vec<String>>,
    pub writable_entries: BTreeMap<usize, String>,
}

impl TagRows {
    fn assignment_error(&mut self, node: usize, message: String) {
        self.errors.entries.insert(node, message.clone());
        self.diagnostics.push(message);
    }

    pub(crate) fn record_errors(&mut self, inputs: &mut super::StoredInputs) {
        if self.errors.file.is_some() || !self.errors.entries.is_empty() {
            inputs
                .errors
                .insert(TAG_VIEW.into(), std::mem::take(&mut self.errors));
        }
    }

    /// Add declaration-backed tags after authored fields have determined empty-node visibility.
    pub(crate) fn apply_required(
        &mut self,
        definitions: &TagDefinitions,
        outline: &Outline,
        view: &mut super::ViewProperties,
    ) {
        let properties = &mut view.rows;
        let declarations = &mut view.declarations;
        if !definitions.has_required_tag_applications() {
            return;
        }
        let mut cache = BTreeMap::new();
        for (node, target) in outline.nodes.iter().enumerate() {
            let authored = self
                .labels
                .get(&node)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let mut additions = Vec::new();
            for owner in std::iter::once(&target.type_tag).chain(authored) {
                let required = cache.entry(owner.to_owned()).or_insert_with_key(|owner| {
                    match definitions.required_tags(owner) {
                        Ok(tags) => tags,
                        Err(error) => {
                            self.diagnostics.push(format!("{owner}: {error}"));
                            Vec::new()
                        }
                    }
                });
                for tag in required.iter() {
                    if !authored.contains(tag) && !additions.contains(tag) {
                        additions.push(tag.clone());
                    }
                }
            }
            if additions.is_empty() {
                continue;
            }
            let tags = self.labels.entry(node).or_default();
            tags.extend(additions);
            let value = tags
                .iter()
                .map(|name| format!("#{name}"))
                .collect::<Vec<_>>()
                .join(" ");
            let rows = Arc::make_mut(properties).entry(node).or_default();
            let existing = declarations
                .range((node, 0)..=(node, usize::MAX))
                .find(|(_, key)| *key == "system.root.tags")
                .map(|(&(_, row), _)| row);
            if let Some(row) = existing {
                rows[row].value = value;
            } else {
                declarations.insert((node, rows.len()), "system.root.tags".into());
                rows.push(Property {
                    name: "tags".into(),
                    value,
                    inline: false,
                });
            }
        }
    }
}

pub(crate) fn tag_properties(
    root: &Path,
    document: &super::ViewSource<'_>,
    (definitions, conflicts): (&TagDefinitions, &BTreeSet<String>),
    candidate: Option<ViewFile>,
    properties: &mut Arc<NodeProperties>,
    edits: &mut EditTargets,
    declarations: &mut BTreeMap<(usize, usize), String>,
) -> TagRows {
    let (path, structure) = (document.path, document.structure);
    let relative = view_path(path, TAG_VIEW);
    let file = match candidate.map_or_else(
        || read_regular(root, &relative).and_then(|bytes| parse(&bytes)),
        Ok,
    ) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => ViewFile::default(),
        Err(e) => {
            let error = format!("{}: {e}", relative.display());
            return TagRows {
                errors: super::ProviderErrors {
                    file: Some(error.clone()),
                    ..Default::default()
                },
                diagnostics: vec![error],
                ..TagRows::default()
            };
        }
    };
    let mut assignments = BTreeMap::<usize, Vec<ViewEntry>>::new();
    for entry in file.entries {
        if let Some(node) = document.target(&entry.anchor) {
            assignments.entry(node).or_default().push(entry);
        }
    }
    let mut result = TagRows::default();
    for (node, target) in structure.outline.nodes.iter().enumerate() {
        let node_path = &target.path;
        if conflicts.contains(node_path) {
            result.assignment_error(node, duplicate(node_path));
            continue;
        }
        let Some(entries) = assignments.get(&node) else {
            result.writable_entries.insert(node, String::new());
            continue;
        };
        let [entry] = entries.as_slice() else {
            result.assignment_error(node, duplicate(node_path));
            continue;
        };
        let assignment = match assignment(definitions, Some(&target.type_tag), entry) {
            Ok(assignment) => assignment,
            Err(error) => {
                result.assignment_error(
                    node,
                    format!("{}: {node_path}: {error}", relative.display()),
                );
                continue;
            }
        };
        let rows = Arc::make_mut(properties).entry(node).or_default();
        if entry.fields.contains_key("tags") {
            declarations.insert((node, rows.len()), "system.root.tags".into());
            let value = assignment
                .tags
                .iter()
                .map(|(name, _)| format!("#{name}"))
                .collect::<Vec<_>>()
                .join(" ");
            rows.push(Property {
                name: "tags".into(),
                value,
                inline: false,
            });
        }
        if let Some(id) = &entry.id {
            result.writable_entries.insert(node, id.clone());
        }
        if let Some(FieldValue::Texts(tags)) = entry.fields.get("tags") {
            result.authored.insert(node, tags.clone());
        }
        result.labels.insert(
            node,
            assignment.tags.into_iter().map(|(id, _)| id).collect(),
        );
        if !entry.properties.is_empty() {
            result.local.insert(node, entry.properties.clone());
            result.requires.insert(node, entry.requires.clone());
        }
        if !entry.owned_empty.is_empty() {
            result.owned_empty.insert(node, entry.owned_empty.clone());
        }
        result.members.insert(node, assignment.member_keys);
        for property in assignment.properties {
            declarations.insert((node, rows.len()), property.key.clone());
            if let Some(id) = &entry.id {
                edits.insert(
                    (node, rows.len()),
                    EditTarget {
                        kind: EditKind::Tag {
                            declaration: property.kind,
                            original: entry.fields[&property.key].clone(),
                        },
                        file: path.to_owned(),
                        node: node_path.clone(),
                        plugin: TAG_VIEW.to_owned(),
                        entry: id.clone(),
                        row_name: property.key.clone(),
                        field: property.key,
                        original: property.value.clone(),
                    },
                );
            }
            rows.push(Property {
                name: property.label,
                value: property.value,
                inline: property.inline,
            });
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::config::Config;
    use ardent_core::view::Status;

    #[test]
    fn reference_diagnostic_identifies_the_extension_that_owns_the_value() -> io::Result<()> {
        let config = Config::from_yaml(
            "schema: 1\nformats: {demo: {}}\ntag-extensions:\n  demo.item:\n    properties: {links: list<reference>}\n    fields: {demo.item.links: ['@[missing.md]']}\n"
        ).map_err(io::Error::other)?;
        let error = validate_references(
            &Candidates::new(),
            &config.tag_definitions,
            &AnchorIndex::new([]),
            &[],
        );
        assert!(
            error[0]
                .1
                .contains("tag-extensions.demo.item.fields.demo.item.links: @[missing.md]")
        );
        Ok(())
    }

    #[test]
    fn a_deleted_tag_field_requires_matching_stored_metadata() -> io::Result<()> {
        let path = "#deleted/0123456789abcdef0123456789abcdef/notes.md#item.1";
        let text = format!(
            "schema: 1\ntag-definitions:\n  review:\n    color: '#334455'\n    properties: {{target: reference}}\n    fields: {{review.target: '@[{path}]'}}\n"
        );
        let config = Config::from_yaml(&text).map_err(io::Error::other)?;
        let candidates = Candidates::new();
        let index = AnchorIndex::new([]);
        let check = |refs: &[Reference]| {
            validate_references(&candidates, &config.tag_definitions, &index, refs).is_empty()
        };
        let mut saved = Reference {
            path: path.into(),
            fingerprint: "1234567890abcdef".into(),
            status: Status::Deleted,
            was: None,
        };
        assert!(check(std::slice::from_ref(&saved)));
        assert!(!check(&[]));
        saved.path.push_str("/another");
        assert!(!check(&[saved]));
        Ok(())
    }
}
