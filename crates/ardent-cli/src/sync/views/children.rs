//! Compose project-owned children after resolving assignments against the source scan.
use std::collections::{BTreeMap, BTreeSet, HashSet, btree_map::Entry};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::outline::{self, Outline};
use ardent_core::tags::{NODE, TAG_VIEW, TagDefinitions};
use ardent_core::view::{AnchorIndex, ParentMoves, Status, ViewEntry, ViewFile};

use super::{Context, Files, blocked, parse, read_regular, resolve, tags, view_path};

#[derive(Default)]
struct Assignments<'a>(BTreeMap<String, Option<&'a ViewEntry>>);

impl<'a> Assignments<'a> {
    fn insert(&mut self, path: String, entry: &'a ViewEntry) {
        match self.0.entry(path) {
            Entry::Vacant(slot) => {
                slot.insert(Some(entry));
            }
            Entry::Occupied(mut slot) => {
                slot.insert(None);
            }
        }
    }

    fn tags(
        &self,
        path: &str,
        type_tag: &str,
        definitions: &TagDefinitions,
    ) -> Option<Vec<String>> {
        let Some(entry) = self.0.get(path) else {
            return Some(Vec::new());
        };
        let assignment = tags::assignment(definitions, Some(type_tag), (*entry)?).ok()?;
        Some(assignment.tags.into_iter().map(|(id, _)| id).collect())
    }

    fn valid_at(&self, path: &str, source: &AnchorIndex<'_>, definitions: &TagDefinitions) -> bool {
        self.tags(path, source.node_type(path).unwrap_or(NODE), definitions)
            .is_some()
    }

    fn children<'d>(
        &self,
        path: &str,
        type_tag: &str,
        definitions: &'d TagDefinitions,
    ) -> Vec<&'d str> {
        let tags = self.tags(path, type_tag, definitions).unwrap_or_default();
        definitions
            .required_children(type_tag, &tags)
            .unwrap_or_default()
    }

    fn supplies(&self, path: &str, source: &AnchorIndex<'_>, definitions: &TagDefinitions) -> bool {
        let Some(parent) = outline::parent_path(path) else {
            return false;
        };
        let segment = &path[parent.len() + 1..];
        self.children(
            parent,
            source.node_type(parent).unwrap_or(NODE),
            definitions,
        )
        .into_iter()
        .any(|name| outline::named_segment(name) == segment)
    }

    fn compose(&self, outline: &mut Outline, definitions: &TagDefinitions) -> io::Result<()> {
        outline
            .add_required_children(|node| self.children(&node.path, &node.type_tag, definitions))
            .map_err(io::Error::other)
    }
}

/// Compose all outlines together so that an assignment can follow its source node across files.
pub(super) fn project(
    root: &Path,
    context: &mut Context,
    files: &Files,
    unreadable: &HashSet<PathBuf>,
    definitions: &TagDefinitions,
    complete: bool,
) -> io::Result<()> {
    project_with_resolution(root, context, files, unreadable, definitions, |_| complete)
}

pub(super) fn project_with_resolution(
    root: &Path,
    context: &mut Context,
    files: &Files,
    unreadable: &HashSet<PathBuf>,
    definitions: &TagDefinitions,
    recover_moved: impl Fn(&Path) -> bool,
) -> io::Result<()> {
    if !definitions.has_required_children() {
        return Ok(());
    }
    let index = context.index();
    let mut assignments = Assignments::default();
    let empty = outline::fingerprint(&[], 0..0, &[]);
    let mut moved = ParentMoves::default();
    let mut empty_entries = Vec::new();
    let entries = files
        .iter()
        .filter(|(path, _)| tags::is_tag_file(path) && !blocked(root, path, unreadable))
        .flat_map(|(path, file)| {
            let recover = recover_moved(path);
            file.view.entries.iter().map(move |entry| (entry, recover))
        })
        .filter(|(entry, _)| entry.anchor.link.status != Status::Deleted);
    for (entry, recover) in entries {
        let old = &entry.anchor.link.path;
        if entry.anchor.link.fingerprint == empty && index.node_type(old).is_none() {
            empty_entries.push((entry, recover));
            continue;
        }
        let mut link = entry.anchor.link.clone();
        resolve::anchor(&index, &mut link, recover);
        moved.record(old, &link);
        assignments.insert(link.path, entry);
    }
    let mut incomplete = unreadable.iter().any(|path| {
        tags::is_tag_file(path)
            || root
                .join(path)
                .symlink_metadata()
                .ok()
                .is_none_or(|meta| meta.is_dir())
    }) || assignments
        .0
        .keys()
        .any(|path| !assignments.valid_at(path, &index, definitions));
    // An empty fingerprint also belongs to source nodes whose entire text is their label.
    // Resolve parents first so a declared child can follow a move before a fingerprint is tried.
    empty_entries.sort_by_key(|(entry, _)| &entry.anchor.link.path);
    for (entry, recover) in empty_entries {
        let old = &entry.anchor.link.path;
        let mut path = moved
            .child(old)
            .map_or_else(|| old.clone(), |(path, _)| path);
        if !incomplete
            && index.node_type(&path).is_none()
            && !assignments.supplies(&path, &index, definitions)
        {
            let mut link = entry.anchor.link.clone();
            if resolve::anchor(&index, &mut link, recover).is_some() {
                moved.record(old, &link);
                path = link.path;
            }
        }
        assignments.insert(path.clone(), entry);
        incomplete |= !assignments.valid_at(&path, &index, definitions);
    }
    drop(index);
    context.incomplete_children = incomplete;
    context.moved_parents = moved;
    for outline in Arc::make_mut(&mut context.outlines).values_mut() {
        assignments.compose(outline, definitions)?;
    }
    Ok(())
}

pub(crate) fn document(
    root: &Path,
    path: &str,
    candidate: Option<&ViewFile>,
    outline: &mut Outline,
    definitions: &TagDefinitions,
    conflicts: &BTreeSet<String>,
) -> io::Result<()> {
    if !definitions.has_required_children() {
        return Ok(());
    }
    if candidate.is_some() {
        return compose_document(candidate, outline, definitions, conflicts);
    }
    let file = read_regular(root, &view_path(path, TAG_VIEW)).and_then(|bytes| parse(&bytes));
    compose_document(file.as_ref().ok(), outline, definitions, conflicts)
}

pub(in crate::sync) fn compose_document(
    file: Option<&ViewFile>,
    outline: &mut Outline,
    definitions: &TagDefinitions,
    conflicts: &BTreeSet<String>,
) -> io::Result<()> {
    let mut assignments = Assignments::default();
    // tag_properties reports invalid YAML in the browser; the source outline remains available.
    if let Some(file) = file {
        for entry in &file.entries {
            if !conflicts.contains(&entry.anchor.link.path) {
                assignments.insert(entry.anchor.link.path.clone(), entry);
            }
        }
    }
    assignments.compose(outline, definitions)
}
