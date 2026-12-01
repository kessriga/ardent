//! Compose project-owned children after resolving assignments against the source scan.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::io;
use std::path::Path;
use std::sync::Arc;

use ardent_core::outline::{self, Outline};
use ardent_core::tags::{TAG_VIEW, TagDefinitions};
use ardent_core::view::{Fields, Status, ViewEntry};

use super::{Context, Files, parse, read_regular, resolve, tags, view_path};

#[derive(Default)]
struct Assignments<'a>(BTreeMap<String, Option<&'a Fields>>);

impl<'a> Assignments<'a> {
    fn insert(&mut self, path: String, entry: &'a ViewEntry) {
        match self.0.entry(path) {
            Entry::Vacant(slot) => {
                slot.insert(Some(&entry.fields));
            }
            Entry::Occupied(mut slot) => {
                slot.insert(None);
            }
        }
    }

    fn compose(&self, outline: &mut Outline, definitions: &TagDefinitions) -> io::Result<()> {
        outline
            .add_required_children(|node| {
                let tags = self
                    .0
                    .get(&node.path)
                    .copied()
                    .flatten()
                    .and_then(|fields| {
                        tags::assignment(definitions, Some(&node.type_tag), fields).ok()
                    })
                    .map(|assignment| {
                        assignment
                            .tags
                            .into_iter()
                            .map(|(name, _)| name)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                definitions
                    .required_children(&node.type_tag, &tags)
                    .unwrap_or_default()
            })
            .map_err(io::Error::other)
    }
}

/// Compose all outlines together so that an assignment can follow its source node across files.
pub(super) fn project(
    context: &mut Context,
    files: &Files,
    definitions: &TagDefinitions,
    complete: bool,
) -> io::Result<()> {
    if !definitions.has_required_children() {
        return Ok(());
    }
    let index = context.index();
    let mut assignments = Assignments::default();
    let empty = outline::fingerprint(&[], 0..0, &[]);
    let mut moved = BTreeMap::new();
    let mut empty_entries = Vec::new();
    let entries = files
        .iter()
        .filter(|(path, _)| tags::is_tag_file(path))
        .flat_map(|(_, file)| &file.view.entries);
    for entry in entries {
        let old = &entry.anchor.link.path;
        if entry.anchor.link.fingerprint == empty && index.node_type(old).is_none() {
            empty_entries.push(entry);
            continue;
        }
        let mut link = entry.anchor.link.clone();
        resolve::anchor(&index, &mut link, complete);
        if &link.path != old && link.status == Status::Confirmed {
            moved.insert(old.clone(), link.path.clone());
        }
        assignments.insert(link.path, entry);
    }
    for entry in empty_entries {
        let old = &entry.anchor.link.path;
        let path = outline::relocated_child(old, &moved).unwrap_or_else(|| old.clone());
        assignments.insert(path, entry);
    }
    drop(index);
    context.moved_parents = moved;
    for outline in Arc::make_mut(&mut context.outlines).values_mut() {
        assignments.compose(outline, definitions)?;
    }
    Ok(())
}

pub(crate) fn document(
    root: &Path,
    path: &str,
    outline: &mut Outline,
    definitions: &TagDefinitions,
    conflicts: &BTreeSet<String>,
) -> io::Result<()> {
    if !definitions.has_required_children() {
        return Ok(());
    }
    let file = read_regular(root, &view_path(path, TAG_VIEW)).and_then(|bytes| parse(&bytes));
    let mut assignments = Assignments::default();
    // tag_properties reports invalid YAML in the browser; the source outline remains available.
    if let Ok(ref file) = file {
        for entry in &file.entries {
            if !conflicts.contains(&entry.anchor.link.path) {
                assignments.insert(entry.anchor.link.path.clone(), entry);
            }
        }
    }
    assignments.compose(outline, definitions)
}
