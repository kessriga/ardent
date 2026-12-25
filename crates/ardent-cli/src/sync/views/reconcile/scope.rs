//! A rename changes entries, reads summaries and replaces complete files.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::structure;
use ardent_core::view::{self, AnchorIndex, Fields, ViewEntry, ViewFile};
use ardent_format::{MAX_SOURCE_BYTES, ViewPlugin};

use super::super::{Candidates, Files, context, plugin_name, resolve, tags};
use super::{EntryMetadata, Heading, Plan, Repairs, Resolution};
use crate::sync::{actions::TagRevisions, config_references::Repair};

pub(super) type Failures = BTreeMap<Slot, String>;
type Slot = (PathBuf, usize);

#[derive(Default)]
pub(in crate::sync) struct Reconciliation {
    files: TagRevisions,
    approval: String,
    metadata: EntryMetadata,
    plan: Plan,
}

impl Reconciliation {
    pub(in crate::sync) fn files(&self) -> &TagRevisions {
        &self.files
    }

    pub(in crate::sync) fn approval(&self) -> &str {
        &self.approval
    }

    pub(in crate::sync) fn metadata(&self) -> &EntryMetadata {
        &self.metadata
    }

    pub(in crate::sync) fn into_plan(self) -> Plan {
        self.plan
    }
}

pub(in crate::sync::views) struct HeadingResult {
    pub changes: Vec<Change>,
    pub owners: BTreeSet<String>,
    pub views: BTreeMap<PathBuf, ViewFile>,
    pub repair: Option<Repair>,
    pub declarations: BTreeSet<String>,
    pub warnings: Vec<String>,
    pub publication: Reconciliation,
}

pub(in crate::sync::views) struct Change {
    pub path: PathBuf,
    pub entry: ViewEntry,
    pub edit: Option<Edit>,
    pub reattach: Option<PathBuf>,
}

pub(in crate::sync::views) struct Edit {
    pub owner: String,
    pub detail: Detail,
    pub moved_to: Option<PathBuf>,
}

pub(in crate::sync::views) enum Detail {
    Anchor,
    Fields,
    FieldsAndReferences,
    References,
}

struct ChangeKind {
    edit: Option<Edit>,
    reattach: Option<PathBuf>,
}

#[derive(Default)]
pub(super) struct HeadingViews {
    pub(super) files: TagRevisions,
    reads: BTreeSet<String>,
    changes: BTreeMap<PathBuf, BTreeMap<usize, ChangeKind>>,
    origins: BTreeMap<PathBuf, BTreeMap<Option<String>, VecDeque<Slot>>>,
    proposal: String,
    plugins: BTreeMap<String, String>,
}

impl Heading<'_> {
    pub(super) fn select(&self, files: &Files, candidates: &mut Candidates) {
        let literals = self.definitions.fixed_string_fields();
        for (path, entries) in candidates {
            let raw = &files[path].view;
            let original = self.before.get(path).unwrap_or(raw);
            let project = tags::is_tag_file(path).then_some(&literals);
            let touches = |entry: &ViewEntry| {
                let mut found = false;
                entry.visit_node_paths(project, |p| found |= self.destinations.contains(p));
                found
            };
            for ((old, input), candidate) in original.entries.iter().zip(&raw.entries).zip(entries)
            {
                if old == input && !touches(input) && !touches(&candidate.entry) {
                    candidate.selected = false;
                }
            }
        }
    }

    pub(super) fn changes(&self, files: &Files, candidates: &Candidates) -> HeadingViews {
        let mut scope = HeadingViews::default();
        for path in self.before.keys() {
            scope.include(files, path);
        }
        for (path, entries) in candidates {
            let raw = &files[path].view;
            let original = self.before.get(path).unwrap_or(raw);
            for (slot, candidate) in entries.iter().enumerate() {
                let old = &original.entries[slot];
                let input = &raw.entries[slot];
                let new = &candidate.entry;
                let moved = candidate.destination != *path;
                if !candidate.selected || (old == new && !moved) {
                    continue;
                }
                let reattached = self.destinations.contains(&new.anchor.link.path)
                    && (moved
                        || old.anchor.link.path == input.anchor.link.path
                            && input.anchor != new.anchor);
                let edit = (old != input || !reattached && old != new).then(|| Edit {
                    owner: old.anchor.link.path.clone(),
                    detail: if old.anchor.link.path != new.anchor.link.path {
                        Detail::Anchor
                    } else if old.fields.iter().eq(new.fields.iter()) {
                        Detail::References
                    } else if old.refs == new.refs {
                        Detail::Fields
                    } else {
                        Detail::FieldsAndReferences
                    },
                    moved_to: (moved && !reattached).then(|| candidate.destination.clone()),
                });
                scope.include(files, path);
                scope.include(files, &candidate.destination);
                scope.changes.entry(path.clone()).or_default().insert(
                    slot,
                    ChangeKind {
                        edit,
                        reattach: reattached.then(|| candidate.destination.clone()),
                    },
                );
            }
        }
        scope
    }
}

impl HeadingViews {
    fn changed(&self, path: &Path, slot: usize) -> bool {
        self.changes
            .get(path)
            .is_some_and(|entries| entries.contains_key(&slot))
    }

    pub(super) fn include(&mut self, files: &Files, path: &Path) {
        self.files
            .entry(path.to_owned())
            .or_insert_with(|| files.get(path).and_then(|stored| stored.digest.clone()));
    }

    pub(super) fn bind(&mut self, candidates: &Candidates, repairs: &Repairs) -> io::Result<()> {
        let mut digest = blake3::Hasher::new();
        serde_json::to_writer(&mut digest, &(&self.files, repairs))?;
        for (path, entries) in candidates {
            if let Some(changes) = self.changes.get(path) {
                for &slot in changes.keys() {
                    let candidate = &entries[slot];
                    serde_json::to_writer(
                        &mut digest,
                        &(path, slot, &candidate.entry, &candidate.destination),
                    )?;
                }
            }
        }
        self.proposal = digest.finalize().to_hex().to_string();
        Ok(())
    }

    // Preserved duplicate or missing IDs retain their relative order.
    pub(super) fn record(
        &mut self,
        destination: &Path,
        entry: &ViewEntry,
        source: &Path,
        slot: usize,
    ) {
        if entry.refs.is_empty() {
            return;
        }
        self.origins
            .entry(destination.to_owned())
            .or_default()
            .entry(entry.id.clone())
            .or_default()
            .push_back((source.to_owned(), slot));
    }

    fn projected_slots(&mut self, plan: &Plan) -> io::Result<BTreeMap<Slot, Slot>> {
        let mut slots = BTreeMap::new();
        let final_views: BTreeMap<_, _> = plan.writes().collect();
        for (path, view) in final_views {
            for (index, entry) in view.entries.iter().enumerate() {
                if entry.refs.is_empty() {
                    continue;
                }
                let source = self
                    .origins
                    .get_mut(path)
                    .and_then(|ids| ids.get_mut(&entry.id))
                    .and_then(VecDeque::pop_front)
                    .ok_or_else(|| {
                        io::Error::other(format!("{}: missing original view entry", path.display()))
                    })?;
                slots.insert((path.to_owned(), index), source);
            }
        }
        self.origins.clear();
        Ok(slots)
    }

    pub(super) fn validate(
        &mut self,
        plan: &Plan,
        mut summaries: context::Summaries,
        previous: &Failures,
        plugins: &[ViewPlugin],
        errors: &mut Vec<String>,
    ) -> io::Result<()> {
        let mut reads = std::mem::take(&mut self.reads);
        let mut slots = self.projected_slots(plan)?;
        let mut reached = vec![false; summaries.rows.len()];
        for (i, row) in summaries.rows.iter_mut().enumerate() {
            if let Some((path, slot)) = slots.remove(&(row.file.clone(), row.slot)) {
                row.file = path;
                row.slot = slot;
            }
            if self.changed(&row.file, row.slot) {
                reached[i] = true;
                reads.append(&mut row.reads);
            }
        }
        while let Some(target) = reads.pop_first() {
            for i in summaries.targets.remove(&target).into_iter().flatten() {
                if !reached[i] {
                    reached[i] = true;
                    reads.append(&mut summaries.rows[i].reads);
                }
            }
        }
        let mut contributors = self
            .changes
            .keys()
            .map(|path| plugin_name(path))
            .collect::<io::Result<BTreeSet<_>>>()?;
        for (row, used) in summaries.rows.iter().zip(reached) {
            if used {
                contributors.insert(plugin_name(&row.file)?);
            }
            if let Some(failure) = &row.failure
                && (used || previous.get(&(row.file.clone(), row.slot)) != Some(&failure.reason))
            {
                errors.push(failure.message.clone());
            }
        }
        self.plugins = plugins
            .iter()
            .filter(|plugin| contributors.contains(plugin.name.as_str()))
            .map(|plugin| (plugin.name.clone(), plugin.revision_hash.clone()))
            .collect();
        Ok(())
    }
}

impl Resolution {
    pub(super) fn finish(
        mut self,
        files: &Files,
        heading: &Heading<'_>,
    ) -> io::Result<HeadingResult> {
        let mut changes = Vec::new();
        let mut owners = BTreeSet::new();
        for (path, entries) in self.candidates {
            let Some(mut changed) = self.scope.changes.remove(&path) else {
                continue;
            };
            for (slot, candidate) in entries.into_iter().enumerate() {
                let Some(change) = changed.remove(&slot) else {
                    continue;
                };
                if let Some(edit) = &change.edit
                    && view::deleted_original_path(&edit.owner).is_none()
                {
                    owners.insert(edit.owner.clone());
                }
                changes.push(Change {
                    path: path.clone(),
                    entry: candidate.entry,
                    edit: change.edit,
                    reattach: change.reattach,
                });
            }
        }
        let results = self.plan.checked_results(MAX_SOURCE_BYTES)?;
        let mut views = BTreeMap::new();
        for path in self.scope.files.keys() {
            let view = results
                .get(path.as_path())
                .copied()
                .or_else(|| files.get(path).map(|stored| &stored.view))
                .ok_or_else(|| {
                    io::Error::other(format!("{}: missing projected view", path.display()))
                })?;
            views.insert(path.clone(), view.clone());
        }
        let config = self
            .repair
            .as_ref()
            .map(|repair| repair.text.as_str())
            .or_else(|| (heading.config != heading.original_config).then_some(heading.config))
            .map(|text| {
                (
                    structure::content_hash(heading.original_config.as_bytes()),
                    structure::content_hash(text.as_bytes()),
                )
            });
        let approval = structure::content_hash(&serde_json::to_vec(&(
            &self.scope.proposal,
            &self.scope.plugins,
            config,
        ))?);
        Ok(HeadingResult {
            owners,
            changes,
            views,
            repair: self.repair,
            declarations: self.declarations,
            warnings: self.warnings,
            publication: Reconciliation {
                files: self.scope.files,
                approval,
                metadata: self.metadata,
                plan: self.plan,
            },
        })
    }
}

// Compare the same input in both projects so an unrelated stale field stays untouched.
fn affected_by_snapshot(
    plugin: &mut ViewPlugin,
    input: &Fields,
    proposed: Option<&Fields>,
) -> bool {
    if proposed.is_some_and(|fields| fields.iter().eq(input.iter())) {
        return false;
    }
    match (plugin.check(input).ok(), proposed) {
        (Some(old), Some(new)) => !old.iter().eq(new.iter()),
        (None, None) => false,
        _ => true,
    }
}

/// Check one snapshot. A validity change can change the layout even if no field changes.
pub(super) fn normalize(
    index: &AnchorIndex<'_>,
    complete: bool,
    candidates: &mut Candidates,
    plugins: &mut [ViewPlugin],
    previous: &mut [ViewPlugin],
    mut scope: Option<&mut HeadingViews>,
    errors: &mut Vec<String>,
) -> io::Result<bool> {
    let mut changed = false;
    for (path, entries) in candidates {
        let name = plugin_name(path)?;
        let Some(plugin) = plugins.iter_mut().find(|p| p.name == name) else {
            continue;
        };
        let mut previous = previous.iter_mut().find(|p| p.name == name);
        for (slot, candidate) in entries.iter_mut().enumerate() {
            let entry = &mut candidate.entry;
            let fields = plugin.check(&entry.fields);
            changed |= candidate.valid != fields.is_ok();
            candidate.valid = fields.is_ok();
            if !candidate.selected {
                if !previous.as_deref_mut().is_some_and(|prior| {
                    affected_by_snapshot(prior, &entry.fields, fields.as_ref().ok())
                }) {
                    continue;
                }
                candidate.selected = true;
            }
            if let Some(selected) = &mut scope
                && selected.changed(path, slot)
            {
                selected.reads.extend(plugin.take_backlink_reads());
            }
            match fields {
                Ok(fields) if !entry.fields.iter().eq(fields.iter()) => {
                    let previous = entry.clone();
                    entry.fields = fields;
                    resolve::resolve_refs(index, entry, complete, None);
                    changed |= *entry != previous;
                }
                Ok(_) => {}
                Err(err) => errors.push(format!(
                    "{}: entry {}: {err}",
                    path.display(),
                    entry.id.as_deref().unwrap_or("(without id)")
                )),
            }
        }
    }
    Ok(changed)
}
