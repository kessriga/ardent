//! A rename changes entries, reads summaries and replaces complete files.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::view::{self, AnchorIndex, Fields, ViewEntry, ViewFile};
use ardent_core::{outline, structure};
use ardent_format::{MAX_SOURCE_BYTES, ViewPlugin};
use serde::Serialize;

use super::super::{Candidates, Files, context, plugin_name, resolve, tags};
use super::{EntryMetadata, Heading, Plan, Repairs, Resolution, Slot};
use crate::sync::{actions::TagRevisions, config_references::Repair};

pub(super) type Failures = BTreeMap<Slot, String>;

#[derive(Default)]
pub(in crate::sync) struct Reconciliation {
    guarded: TagRevisions,
    approval: String,
    metadata: EntryMetadata,
    plan: Plan,
}

impl Reconciliation {
    /// Guard every affected file through refresh, including references that need no rewrite.
    pub(in crate::sync) fn files(&self) -> &TagRevisions {
        &self.guarded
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

#[derive(Serialize)]
pub(in crate::sync::views) struct Change {
    pub path: PathBuf,
    pub entry: ViewEntry,
    pub slot: usize,
    pub position: Option<usize>,
    pub assigned_id: Option<String>,
    pub added_creation_time: bool,
    pub edit: Option<Edit>,
    pub reattach: Option<PathBuf>,
}

#[derive(Serialize)]
pub(in crate::sync::views) struct Edit {
    owner: String,
    pub original_anchor: String,
    pub detail: Detail,
    pub moved_to: Option<PathBuf>,
}

#[derive(Serialize)]
pub(in crate::sync::views) enum Detail {
    Anchor,
    Fields,
    FieldsAndReferences,
    References,
    LiveReferences,
}

#[derive(Serialize, PartialEq)]
enum Reason {
    Edit,
    Backlink,
    Metadata,
}

#[derive(Serialize)]
struct Affected {
    reason: Reason,
    content_changed: bool,
    destination: PathBuf,
    position: usize,
}

impl Affected {
    fn is_edit(&self) -> bool {
        self.reason == Reason::Edit || self.content_changed
    }
}

#[derive(Default, PartialEq)]
pub(super) struct Dependencies {
    indirect: BTreeSet<Slot>,
    readers: BTreeSet<Slot>,
    targets: BTreeSet<String>,
}

#[derive(Default)]
pub(super) struct HeadingViews {
    pub(super) files: TagRevisions,
    observed: Dependencies,
    reads: BTreeMap<Slot, BTreeSet<String>>,
    affected: BTreeMap<PathBuf, BTreeMap<usize, Affected>>,
    origins: BTreeMap<PathBuf, BTreeMap<Option<String>, VecDeque<Slot>>>,
    pub(super) affected_ids: BTreeSet<String>,
    pub(super) repairs: Repairs,
    plugins: BTreeMap<String, String>,
}

impl Heading<'_> {
    fn touches(
        &self,
        input: &ViewEntry,
        resolved: &ViewEntry,
        literals: Option<&BTreeSet<String>>,
    ) -> bool {
        let mut stored = false;
        input.visit_node_paths(literals, |path| stored |= self.destinations.contains(path));
        // A matching fingerprint alone cannot bring an unrelated file's anchor into a rename.
        stored
            || resolved
                .refs
                .iter()
                .any(|link| self.destinations.contains(&link.path))
            || !resolved
                .disabled_action_candidates
                .is_disjoint(self.destinations)
            || (self.destinations.contains(&resolved.anchor.link.path)
                && outline::source_file(&input.anchor.link.path) == self.document.file)
    }

    pub(super) fn changes(
        &self,
        files: &Files,
        candidates: &Candidates,
        dependencies: &Dependencies,
    ) -> HeadingViews {
        let literals = self.definitions.fixed_string_fields();
        let mut scope = HeadingViews::default();
        scope.observed.readers.clone_from(&dependencies.readers);
        for path in self.before.keys() {
            scope.include(files, path);
        }
        for (path, entries) in candidates {
            let raw = &files[path].view;
            let original = self.before.get(path).unwrap_or(raw);
            let project = tags::is_tag_file(path).then_some(&literals);
            for (slot, candidate) in entries.iter().enumerate() {
                let input = &raw.entries[slot];
                let new = &candidate.entry;
                let changed = original.entries[slot] != *new || candidate.destination != *path;
                let reason = if original.entries[slot] != *input
                    || self.touches(input, new, project)
                    || ((changed || !candidate.valid)
                        && dependencies.indirect.contains(&(path.clone(), slot)))
                {
                    Reason::Edit
                } else if input.refs.iter().chain(&new.refs).any(|link| {
                    !link.status.is_orphan() && dependencies.targets.contains(&link.path)
                }) {
                    // A read can reach a missing backlink or retire a stale one.
                    Reason::Backlink
                } else {
                    continue;
                };
                if let Some(id) = &new.id {
                    scope.affected_ids.insert(id.clone());
                }
                let destination = if candidate.valid {
                    &candidate.destination
                } else {
                    path
                };
                if candidate.valid && (changed || new.id.is_none() || new.created.is_none()) {
                    scope.include(files, path);
                    scope.include(files, destination);
                }
                scope.affected.entry(path.clone()).or_default().insert(
                    slot,
                    Affected {
                        reason,
                        content_changed: candidate.valid && changed,
                        destination: destination.clone(),
                        position: slot,
                    },
                );
            }
        }
        scope
    }

    fn describe(
        &self,
        path: &Path,
        slot: usize,
        affected: &Affected,
        input: &ViewEntry,
        entry: &ViewEntry,
    ) -> Change {
        let old = self
            .before
            .get(path)
            .map_or(input, |view| &view.entries[slot]);
        let moved = affected.destination != path;
        let remapped = old.anchor.link.path != input.anchor.link.path;
        let reattached = affected.reason == Reason::Edit
            && self.destinations.contains(&entry.anchor.link.path)
            && (moved || !remapped);
        let edit = (affected.is_edit() && (!reattached || remapped)).then(|| Edit {
            // A rename checks its pre-edit owner. A recovered anchor already moved on disk.
            owner: if remapped {
                old.anchor.link.path.clone()
            } else {
                entry.anchor.link.path.clone()
            },
            original_anchor: old.anchor.link.path.clone(),
            detail: if !affected.content_changed {
                Detail::LiveReferences
            } else if old.anchor.link.path != entry.anchor.link.path {
                Detail::Anchor
            } else if old.fields.iter().eq(entry.fields.iter()) {
                Detail::References
            } else if old.refs == entry.refs {
                Detail::Fields
            } else {
                Detail::FieldsAndReferences
            },
            moved_to: (moved && !reattached).then(|| affected.destination.clone()),
        });
        Change {
            path: path.to_owned(),
            slot,
            position: (moved || affected.position != slot).then_some(affected.position),
            assigned_id: entry.id.clone().filter(|_| old.id != entry.id),
            added_creation_time: old.created.is_none() && entry.created.is_some(),
            entry: entry.clone(),
            edit,
            reattach: reattached.then(|| affected.destination.clone()),
        }
    }
}

impl HeadingViews {
    pub(super) fn participates(&self, path: &Path, slot: usize) -> bool {
        self.affected(path, slot).is_some()
    }

    fn affected(&self, path: &Path, slot: usize) -> Option<&Affected> {
        self.affected.get(path)?.get(&slot)
    }

    fn changed(&self, path: &Path, slot: usize) -> bool {
        self.affected(path, slot).is_some_and(Affected::is_edit)
    }

    pub(super) fn affected_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.affected.keys().chain(self.files.keys())
    }

    pub(super) fn include(&mut self, files: &Files, path: &Path) {
        self.files
            .entry(path.to_owned())
            .or_insert_with(|| files.get(path).and_then(|stored| stored.digest.clone()));
    }

    fn approval(
        &self,
        changes: &[Change],
        views: &mut BTreeMap<PathBuf, ViewFile>,
        config: Option<(String, String)>,
    ) -> io::Result<String> {
        let mut digest = blake3::Hasher::new();
        serde_json::to_writer(
            &mut digest,
            &(
                &self.files,
                &self.repairs,
                &self.plugins,
                config,
                &self.affected,
            ),
        )?;
        // Written entries are bound below in final order. Bind just the inputs read elsewhere.
        for change in changes {
            if !self.files.contains_key(&change.path) {
                serde_json::to_writer(&mut digest, change)?;
            }
        }
        for (path, view) in views {
            serde_json::to_writer(&mut digest, &(path, view.entries.len()))?;
            for entry in &mut view.entries {
                // Authored timestamps are bound by the original revisions. Generated times vary across previews.
                let created = entry.created.take();
                serde_json::to_writer(&mut digest, &(created.is_some(), &*entry))?;
                entry.created = created;
            }
        }
        Ok(digest.finalize().to_hex().to_string())
    }

    // Preserved duplicate or missing IDs retain their relative order.
    pub(super) fn record(
        &mut self,
        destination: &Path,
        entry: &ViewEntry,
        source: &Path,
        slot: usize,
    ) {
        self.origins
            .entry(destination.to_owned())
            .or_default()
            .entry(entry.id.clone())
            .or_default()
            .push_back((source.to_owned(), slot));
    }

    fn projected_slots(&mut self, plan: &Plan, files: &Files) -> io::Result<BTreeMap<Slot, Slot>> {
        let mut slots = BTreeMap::new();
        let final_views: BTreeMap<_, _> = plan.writes().collect();
        for (path, view) in final_views {
            for (index, entry) in view.entries.iter().enumerate() {
                let source = self
                    .origins
                    .get_mut(path)
                    .and_then(|ids| ids.get_mut(&entry.id))
                    .and_then(VecDeque::pop_front)
                    .ok_or_else(|| {
                        io::Error::other(format!("{}: missing original view entry", path.display()))
                    })?;
                let (file, slot) = &source;
                let input = &files[file].view.entries[*slot];
                if *slot != index || input.id != entry.id || input.created != entry.created {
                    self.affected
                        .entry(file.clone())
                        .or_default()
                        .entry(*slot)
                        .or_insert_with(|| Affected {
                            reason: Reason::Metadata,
                            content_changed: false,
                            destination: path.to_owned(),
                            position: index,
                        })
                        .position = index;
                }
                if !entry.refs.is_empty() {
                    slots.insert((path.to_owned(), index), source);
                }
            }
        }
        self.origins.clear();
        Ok(slots)
    }

    pub(super) fn validate(
        &mut self,
        plan: &Plan,
        files: &Files,
        mut summaries: context::Summaries,
        previous: &Failures,
        plugins: &[ViewPlugin],
        errors: &mut Vec<String>,
    ) -> io::Result<Dependencies> {
        let mut slots = self.projected_slots(plan, files)?;
        let mut observed = std::mem::take(&mut self.observed);
        let mut reads = std::mem::take(&mut observed.targets);
        let mut reached = vec![false; summaries.rows.len()];
        for (i, row) in summaries.rows.iter_mut().enumerate() {
            if let Some((path, slot)) = slots.remove(&(row.file.clone(), row.slot)) {
                row.file = path;
                row.slot = slot;
            }
            if let Some(mut checks) = self.reads.remove(&(row.file.clone(), row.slot)) {
                row.reads.append(&mut checks);
            }
            if self.changed(&row.file, row.slot) {
                reached[i] = true;
                reads.append(&mut row.reads);
            }
        }
        // An entry can check backlinks without contributing a summary itself.
        for (_, mut checks) in std::mem::take(&mut self.reads) {
            reads.append(&mut checks);
        }
        while let Some(target) = reads.pop_first() {
            for i in summaries.targets.remove(&target).into_iter().flatten() {
                if !reached[i] {
                    reached[i] = true;
                    reads.append(&mut summaries.rows[i].reads);
                }
            }
            observed.targets.insert(target);
        }
        let mut contributors = self
            .affected
            .iter()
            .filter(|(_, entries)| entries.values().any(|a| a.reason != Reason::Metadata))
            .map(|(path, _)| plugin_name(path))
            .chain(observed.readers.iter().map(|(path, _)| plugin_name(path)))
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
        Ok(observed)
    }
}

impl Resolution {
    pub(super) fn finish(self, files: &Files, heading: &Heading<'_>) -> io::Result<HeadingResult> {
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
        let mut changes = Vec::new();
        let mut metadata = EntryMetadata::default();
        let mut owners = BTreeSet::new();
        for (path, entries) in &self.scope.affected {
            for (&slot, affected) in entries {
                let input = &files[path].view.entries[slot];
                let entry = if let Some(view) = views.get(&affected.destination) {
                    view.entries.get(affected.position).ok_or_else(|| {
                        io::Error::other(format!(
                            "{}: missing projected entry",
                            affected.destination.display()
                        ))
                    })?
                } else {
                    input
                };
                let change = heading.describe(path, slot, affected, input, entry);
                // Only allocations that survive publication belong to a later hosted step.
                if let Some(id) = &change.assigned_id {
                    metadata
                        .ids
                        .entry(path.clone())
                        .or_default()
                        .insert(slot, id.clone());
                }
                if change.added_creation_time {
                    metadata.created.clone_from(&entry.created);
                }
                if let Some(edit) = &change.edit
                    && view::deleted_original_path(&edit.owner).is_none()
                {
                    owners.insert(edit.owner.clone());
                }
                changes.push(change);
            }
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
        let approval = self.scope.approval(&changes, &mut views, config)?;
        let mut guarded = self.scope.files;
        let keepers = self
            .scope
            .repairs
            .keepers
            .values()
            .flatten()
            .map(|owner| &owner.file);
        for path in changes.iter().map(|change| &change.path).chain(keepers) {
            guarded
                .entry(path.clone())
                .or_insert_with(|| files[path].digest.clone());
        }
        Ok(HeadingResult {
            owners,
            changes,
            views,
            repair: self.repair,
            declarations: self.declarations,
            warnings: self.warnings,
            publication: Reconciliation {
                guarded,
                approval,
                metadata,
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
    match (plugin.check(input).ok(), proposed) {
        (Some(old), Some(new)) => !old.iter().eq(new.iter()),
        (None, None) => false,
        _ => true,
    }
}

impl HeadingViews {
    // Compare the scoped writes with the original snapshot to find indirect edits.
    // Rechecking a contributor's resolved fields also traces the reads needed to reproduce them.
    pub(super) fn check_fields(
        &mut self,
        index: &AnchorIndex<'_>,
        files: &Files,
        candidates: &Candidates,
        plugins: &mut [ViewPlugin],
        previous: &mut [ViewPlugin],
        errors: &mut Vec<String>,
    ) -> io::Result<()> {
        for (path, entries) in candidates {
            let name = plugin_name(path)?;
            let Some(plugin) = plugins.iter_mut().find(|p| p.name == name) else {
                continue;
            };
            let mut previous = previous.iter_mut().find(|p| p.name == name);
            for (slot, candidate) in entries.iter().enumerate() {
                let input = &files[path].view.entries[slot].fields;
                let proposed = plugin.check(input);
                let key = (path.clone(), slot);
                let mut reads = plugin.take_backlink_reads();
                if let Some(prior) = previous.as_deref_mut()
                    && affected_by_snapshot(prior, input, proposed.as_ref().ok())
                {
                    self.observed.indirect.insert(key.clone());
                    // A second move can restore the first backlink. Keep checking the reader
                    // that exposed the ordering change even when its own write disappears.
                    if !reads.is_empty() {
                        self.observed.readers.insert(key.clone());
                    }
                }
                if self.observed.readers.contains(&key) {
                    self.observed.targets.append(&mut reads);
                }
                if !self.participates(path, slot) || (!candidate.valid && !self.changed(path, slot))
                {
                    continue;
                }
                let entry = &candidate.entry;
                let checked = if input.iter().eq(entry.fields.iter()) {
                    proposed
                } else {
                    let checked = plugin.check(&entry.fields);
                    reads.extend(plugin.take_backlink_reads());
                    checked
                };
                if !reads.is_empty() {
                    self.reads.insert(key, reads);
                }
                let reason = match checked {
                    Ok(fields) => {
                        if candidate.valid
                            && resolve::field_update(index, entry, fields, true).is_none()
                        {
                            continue;
                        }
                        "the planned view does not reproduce the resolved fields".to_owned()
                    }
                    Err(error) => error.to_string(),
                };
                errors.push(format!(
                    "{}: entry {}: {reason}",
                    path.display(),
                    entry.id.as_deref().unwrap_or("(without id)")
                ));
            }
        }
        Ok(())
    }
}
