//! A rename changes entries, reads summaries and replaces complete files.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::structure;
use ardent_core::view::{self, AnchorIndex, Fields, ViewEntry, ViewFile};
use ardent_format::{MAX_SOURCE_BYTES, RuntimeError, ViewPlugin};
use serde::Serialize;

use super::super::{
    Candidate, Candidates, Files, Participation, context, plugin_name, resolve, tags,
};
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
    pub edit: Option<Edit>,
    pub reattach: Option<PathBuf>,
}

#[derive(Serialize)]
pub(in crate::sync::views) struct Edit {
    pub owner: String,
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
    pub(super) affected_ids: BTreeSet<String>,
    pub(super) repairs: Repairs,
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
                    candidate.participation = Participation::Preserved;
                }
            }
        }
    }

    pub(super) fn changes(
        &self,
        files: &Files,
        candidates: &Candidates,
        backlinks: &BTreeSet<Slot>,
    ) -> HeadingViews {
        let mut scope = HeadingViews::default();
        for path in self.before.keys() {
            scope.include(files, path);
        }
        // Assigning an ID can reorder the backlinks a changed entry reads.
        for (path, slot) in backlinks {
            if let Some(id) = &files[path].view.entries[*slot].id {
                scope.affected_ids.insert(id.clone());
            } else {
                scope.include(files, path);
            }
        }
        for (path, entries) in candidates {
            let raw = &files[path].view;
            let original = self.before.get(path).unwrap_or(raw);
            for (slot, candidate) in entries.iter().enumerate() {
                if !candidate.selected() {
                    continue;
                }
                let old = &original.entries[slot];
                let input = &raw.entries[slot];
                let new = &candidate.entry;
                let moved = candidate.destination != *path;
                let unchanged = old == new && !moved;
                if unchanged && !matches!(candidate.participation, Participation::Direct) {
                    continue;
                }
                let reattached = self.destinations.contains(&new.anchor.link.path)
                    && (moved || old.anchor.link.path == input.anchor.link.path);
                let edit =
                    (!reattached || old.anchor.link.path != input.anchor.link.path).then(|| Edit {
                        owner: old.anchor.link.path.clone(),
                        detail: if unchanged {
                            Detail::LiveReferences
                        } else if old.anchor.link.path != new.anchor.link.path {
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
                // A stored reference can become live without changing any bytes.
                if !unchanged || new.id.is_none() || new.created.is_none() {
                    scope.include(files, path);
                    scope.include(files, &candidate.destination);
                }
                if let Some(id) = &new.id {
                    scope.affected_ids.insert(id.clone());
                }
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

    pub(super) fn affected_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.changes.keys().chain(self.files.keys())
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
            &(&self.files, &self.repairs, &self.plugins, config, changes),
        )?;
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
    ) -> io::Result<BTreeSet<Slot>> {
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
        let mut backlinks = BTreeSet::new();
        for (row, used) in summaries.rows.iter().zip(reached) {
            if used {
                contributors.insert(plugin_name(&row.file)?);
                if !self.changed(&row.file, row.slot) {
                    backlinks.insert((row.file.clone(), row.slot));
                }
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
        Ok(backlinks)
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
        let approval = self.scope.approval(&changes, &mut views, config)?;
        let mut guarded = self.scope.files;
        let keepers = self.scope.repairs.keepers.values().map(|owner| &owner.file);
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

impl Candidate {
    fn check_fields(
        &mut self,
        plugin: &mut ViewPlugin,
        previous: Option<&mut ViewPlugin>,
        reads: Option<&mut BTreeSet<String>>,
    ) -> Result<Fields, RuntimeError> {
        // An intermediate move can change the first backlink for only one round.
        let original = match &self.participation {
            Participation::Direct => return plugin.check(&self.entry.fields),
            Participation::Preserved => &self.entry,
            Participation::Indirect(original) => original,
        };
        let proposed = plugin.check(&original.fields);
        if !previous.is_some_and(|prior| {
            affected_by_snapshot(prior, &original.fields, proposed.as_ref().ok())
        }) {
            if let Participation::Indirect(original) =
                std::mem::replace(&mut self.participation, Participation::Preserved)
            {
                self.entry = *original;
            }
            return proposed;
        }
        if matches!(self.participation, Participation::Preserved) {
            self.participation = Participation::Indirect(Box::new(self.entry.clone()));
            return proposed;
        }
        proposed?;
        if let Some(reads) = reads {
            reads.extend(plugin.take_backlink_reads());
        }
        plugin.check(&self.entry.fields)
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
            let mut reads = scope
                .as_deref_mut()
                .filter(|s| s.changed(path, slot))
                .map(|s| &mut s.reads);
            let selected = candidate.selected();
            let fields =
                candidate.check_fields(plugin, previous.as_deref_mut(), reads.as_deref_mut());
            changed |= selected != candidate.selected() || candidate.valid != fields.is_ok();
            candidate.valid = fields.is_ok();
            if !candidate.selected() {
                continue;
            }
            if let Some(reads) = reads {
                reads.extend(plugin.take_backlink_reads());
            }
            let entry = &mut candidate.entry;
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
