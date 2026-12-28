//! Select heading edits and the entries their plugins need.
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;

use ardent_core::outline;
use ardent_core::view::{self, AnchorIndex, Fields, Reference, ViewEntry, ViewFile};
use serde::Serialize;

use super::super::{Candidate, Files, tags};
use super::{Originals, Slot};
use crate::sync::config_references;

pub(in crate::sync::views) struct HeadingScope {
    pub(in crate::sync::views) destinations: BTreeSet<String>,
    pub(super) declarations: config_references::SavedReferences,
    direct: BTreeSet<Slot>,
    pub(in crate::sync::views) needs_project: bool,
}

impl HeadingScope {
    pub(in crate::sync::views) fn inspect(
        index: &AnchorIndex<'_>,
        file: &str,
        paths: &BTreeMap<String, String>,
        files: &Files,
        before: &BTreeMap<PathBuf, ViewFile>,
        literals: &BTreeSet<String>,
        config: &str,
    ) -> io::Result<Self> {
        let reverse = paths
            .iter()
            .map(|(old, new)| (new.clone(), old.clone()))
            .collect();
        let destinations: BTreeSet<_> = index
            .nodes()
            .filter(|node| outline::remap_path(&reverse, &node.path).is_some())
            .map(|node| node.path.clone())
            .collect();
        let missing = |link: &Reference| {
            index.node_type(&link.path).is_none()
                && view::deleted_original_path(&link.path).is_none()
        };
        let possible_match = |link: &Reference| {
            missing(link) && index.matching_paths(&link.fingerprint).next().is_some()
        };
        let originals = Originals {
            files,
            before: Some(before),
        };
        let declarations = config_references::saved_references(
            config,
            index,
            Some(originals.references()),
            Some(paths),
        )?;
        let mut needs_project = declarations.values().any(possible_match);
        let mut direct = BTreeSet::new();
        for (path, stored) in files {
            let original = originals.view(path, &stored.view);
            let project = tags::is_tag_file(path).then_some(literals);
            for (slot, entry) in stored.view.entries.iter().enumerate() {
                let anchor = &entry.anchor.link;
                let markers = entry.reference_markers(project);
                let touched = original.entries[slot] != *entry
                    || destinations.contains(&anchor.path)
                    || !entry.disabled_action_candidates.is_disjoint(&destinations)
                    || markers.iter().any(|path| destinations.contains(*path))
                    // Retire cached links that would otherwise become backlinks at the destination.
                    || entry.refs.iter().any(|link| destinations.contains(&link.path));
                if touched {
                    direct.insert((path.clone(), slot));
                }
                if needs_project {
                    continue;
                }
                let mut cached = entry
                    .refs
                    .iter()
                    .filter(|link| markers.contains(link.path.as_str()));
                needs_project = if touched {
                    missing(anchor)
                        || cached.any(missing)
                        || markers
                            .iter()
                            .copied()
                            .chain(entry.disabled_action_candidates.iter().map(String::as_str))
                            .any(|path| outline::source_file(path) != file)
                } else {
                    (outline::source_file(&anchor.path) == file && possible_match(anchor))
                        || cached.any(possible_match)
                };
            }
        }
        Ok(Self {
            destinations,
            declarations,
            direct,
            needs_project,
        })
    }

    pub(super) fn select(
        &self,
        file: &str,
        key: &Slot,
        old: &ViewEntry,
        input: &ViewEntry,
        candidate: &Candidate,
        dependencies: &Dependencies,
    ) -> Option<Affected> {
        let new = &candidate.entry;
        let moved = candidate.destination != key.0;
        let changed = moved || old != new;
        // A matching fingerprint alone cannot bring an unrelated file's anchor into a rename.
        let destination = self.destinations.contains(&new.anchor.link.path);
        let edit = self.direct.contains(key)
            || new
                .refs
                .iter()
                .any(|link| self.destinations.contains(&link.path))
            || !new
                .disabled_action_candidates
                .is_disjoint(&self.destinations)
            || (destination && outline::source_file(&input.anchor.link.path) == file)
            || dependencies.indirect.contains(key);
        // A read can reach a missing backlink or retire a stale one.
        if !edit
            && !input
                .refs
                .iter()
                .chain(&new.refs)
                .any(|link| !link.status.is_orphan() && dependencies.targets.contains(&link.path))
        {
            return None;
        }
        let participation = if edit || (changed && candidate.valid) {
            let original_anchor = &old.anchor.link.path;
            let remapped = original_anchor != &input.anchor.link.path;
            // The heading action checks the pre-edit owners of projected destinations.
            let owner = (!destination).then_some(&new.anchor.link.path);
            let detail = if destination && (moved || !remapped) {
                Detail::Reattach(candidate.destination.clone())
            } else if !changed || !candidate.valid {
                Detail::LiveReferences
            } else if original_anchor != &new.anchor.link.path {
                Detail::Anchor
            } else if old.fields.iter().eq(new.fields.iter()) {
                Detail::References
            } else if old.refs == new.refs {
                Detail::Fields
            } else {
                Detail::FieldsAndReferences
            };
            Participation::Edit(Edit {
                original_anchor: original_anchor.clone(),
                owner: owner
                    .filter(|path| view::deleted_original_path(path).is_none())
                    .cloned(),
                detail,
                moved_to: (moved && !destination).then(|| candidate.destination.clone()),
            })
        } else {
            Participation::Backlink
        };
        let write = candidate.valid && (changed || new.id.is_none() || new.created.is_none());
        Some(Affected {
            participation,
            write_to: write.then(|| candidate.destination.clone()),
            position: key.1,
        })
    }
}

#[derive(Serialize)]
pub(super) struct Affected {
    pub(super) participation: Participation,
    pub(super) write_to: Option<PathBuf>,
    pub(super) position: usize,
}

#[derive(Clone, Serialize)]
pub(in crate::sync::views) enum Participation {
    Edit(Edit),
    Backlink,
    Metadata,
}

#[derive(Clone, Serialize)]
pub(in crate::sync::views) struct Edit {
    pub(super) owner: Option<String>,
    pub original_anchor: String,
    pub detail: Detail,
    pub moved_to: Option<PathBuf>,
}

#[derive(Clone, Serialize)]
pub(in crate::sync::views) enum Detail {
    Reattach(PathBuf),
    Anchor,
    Fields,
    FieldsAndReferences,
    References,
    LiveReferences,
}

#[derive(Default, PartialEq)]
pub(super) struct Dependencies {
    indirect: BTreeSet<Slot>,
    pub(super) readers: BTreeSet<Slot>,
    pub(super) targets: BTreeSet<String>,
}

impl Dependencies {
    pub(super) fn observe(
        &mut self,
        key: &Slot,
        input: &Fields,
        previous: Option<&Fields>,
        proposed: Option<&Fields>,
        candidate: &Candidate,
        reads: &mut BTreeSet<String>,
    ) {
        let differs = |other: Option<&Fields>| match (other, proposed) {
            (Some(a), Some(b)) => !a.iter().eq(b.iter()),
            (None, None) => false,
            _ => true,
        };
        if differs(previous) {
            if !candidate.valid || !input.iter().eq(candidate.entry.fields.iter()) {
                self.indirect.insert(key.clone());
            }
            // Keep a move that restores backlink order even if the reader needs no write.
            if !reads.is_empty() && differs(candidate.valid.then_some(&candidate.entry.fields)) {
                self.readers.insert(key.clone());
            }
        }
        if self.readers.contains(key) {
            self.targets.append(reads);
        }
    }
}
