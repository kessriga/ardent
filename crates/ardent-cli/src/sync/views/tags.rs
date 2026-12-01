//! Project-owned tag assignments participate in ordinary stored view anchor recovery.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::sync::Arc;

use ardent_core::properties::{EditKind, EditTarget, EditTargets, NodeProperties, Property};
use ardent_core::structure::Structure;
use ardent_core::tags::{AssignmentError, TAG_VIEW, TagAssignment, TagDefinitions};
use ardent_core::theme::Rgb;
use ardent_core::view::{AnchorIndex, Fields, ViewEntry};

use super::{Candidates, parse, read_regular, view_path};

pub(super) fn is_tag_file(path: &Path) -> bool {
    path.file_stem().and_then(|name| name.to_str()) == Some(TAG_VIEW)
}

pub(super) fn assignment(
    definitions: &TagDefinitions,
    type_tag: Option<&str>,
    fields: &Fields,
) -> Result<TagAssignment, AssignmentError> {
    definitions.assignment_for_type(type_tag, fields)
}

pub(super) fn validate(
    candidates: &mut Candidates,
    definitions: &TagDefinitions,
    index: &AnchorIndex<'_>,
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
            if let Err(error) = assignment(definitions, index.node_type(node), &entry.fields) {
                candidate.valid = false;
                // Sync already reports the missing package or failed scan that prevents validation.
                if matches!(error, AssignmentError::UnavailableBase(_)) {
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

pub(super) fn duplicate(node: &str) -> String {
    format!("Multiple @tags.yaml entries assign tags to {node}")
}

type TagLabels = BTreeMap<usize, Vec<(String, Rgb)>>;
type MemberKeys = BTreeMap<usize, Vec<String>>;

/// Read the resolved assignment for the exact source node after sync has reconciled its anchor.
pub(in crate::sync) fn assigned_tags(
    dir: &Path,
    file: &str,
    node: &ardent_core::outline::Node,
    definitions: &TagDefinitions,
    conflicts: &BTreeSet<String>,
) -> io::Result<Vec<String>> {
    if conflicts.contains(&node.path) {
        return Err(io::Error::other(duplicate(&node.path)));
    }
    let path = view_path(file, TAG_VIEW);
    if super::blocked(dir, &path, &super::files::pending_endpoints(dir)?) {
        return Err(io::Error::other(
            "The tag assignment has a pending move. Retry after sync.",
        ));
    }
    let tags = match read_regular(dir, &path).and_then(|bytes| parse(&bytes)) {
        Ok(tags) => tags,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut entries = tags.entries.iter().filter(|entry| {
        entry.anchor.link.path == node.path
            && entry.anchor.link.status != ardent_core::view::Status::Orphan
    });
    let Some(entry) = entries.next() else {
        return Ok(Vec::new());
    };
    if entries.next().is_some() {
        return Err(io::Error::other(duplicate(&node.path)));
    }
    let assignment =
        assignment(definitions, Some(&node.type_tag), &entry.fields).map_err(io::Error::other)?;
    Ok(assignment.tags.into_iter().map(|(id, _)| id).collect())
}

pub(crate) fn tag_properties(
    root: &Path,
    path: &str,
    structure: &Structure,
    (definitions, conflicts): (&TagDefinitions, &BTreeSet<String>),
    properties: &mut Arc<NodeProperties>,
    edits: &mut EditTargets,
    declarations: &mut BTreeMap<(usize, usize), String>,
) -> (TagLabels, Vec<String>, MemberKeys) {
    let relative = view_path(path, TAG_VIEW);
    let file = match read_regular(root, &relative).and_then(|bytes| parse(&bytes)) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Default::default(),
        Err(e) => {
            return (
                BTreeMap::new(),
                vec![format!("{}: {e}", relative.display())],
                BTreeMap::new(),
            );
        }
    };
    let mut assignments = BTreeMap::<usize, Vec<ViewEntry>>::new();
    for entry in file.entries {
        if let Some(node) = entry.anchor.target(&structure.outline) {
            assignments.entry(node).or_default().push(entry);
        }
    }
    let mut labels = BTreeMap::new();
    let mut diagnostics = Vec::new();
    let mut member_keys = BTreeMap::new();
    for (node, entries) in assignments {
        let target = &structure.outline.nodes[node];
        let node_path = &target.path;
        if conflicts.contains(node_path) {
            diagnostics.push(duplicate(node_path));
            continue;
        }
        let [entry] = entries.as_slice() else {
            diagnostics.push(duplicate(node_path));
            continue;
        };
        let assignment = match assignment(definitions, Some(&target.type_tag), &entry.fields) {
            Ok(assignment) => assignment,
            Err(error) => {
                diagnostics.push(format!("{}: {node_path}: {error}", relative.display()));
                continue;
            }
        };
        let rows = Arc::make_mut(properties).entry(node).or_default();
        if entry.fields.contains_key("tags") {
            declarations.insert((node, rows.len()), "root.tags".into());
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
        labels.insert(node, assignment.tags);
        member_keys.insert(node, assignment.member_keys);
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
    (labels, diagnostics, member_keys)
}
