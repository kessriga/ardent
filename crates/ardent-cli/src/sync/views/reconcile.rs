//! Decide entry identities, ordering and file transitions before any view is written.
use std::collections::{BTreeMap, HashSet, btree_map::Entry};
use std::io;
use std::path::{Path, PathBuf};

use super::{Candidates, Files, blocked, files, parse_view, tags};
use ardent_core::view::{self, ViewEntry, ViewFile};

#[derive(Default)]
pub(in crate::sync) struct Plan {
    updates: BTreeMap<PathBuf, ViewFile>,
    moves: Vec<files::Batch>,
    invalid_tags: HashSet<PathBuf>,
}

impl Plan {
    pub(super) fn prepare(
        root: &Path,
        files: &Files,
        unreadable: &HashSet<PathBuf>,
        candidates: Candidates,
        preserve: impl Fn(&Path) -> bool,
        errors: &mut Vec<String>,
        warnings: &mut Vec<String>,
    ) -> io::Result<Self> {
        let mut used = files
            .values()
            .flat_map(|file| file.view.entries.iter().filter_map(|e| e.id.clone()))
            .collect::<HashSet<_>>();
        // Entries that cannot be rewritten keep their IDs regardless of file order.
        let mut owners = BTreeMap::new();
        let mut reserve = |path: &Path, id: &str| {
            if let Some(first) = owners.insert(id.to_owned(), path.to_owned()) {
                let message = format!(
                    "duplicate entry {id} in {} and {} cannot be repaired while both entries are preserved",
                    root.join(first).display(),
                    root.join(path).display()
                );
                if !errors.contains(&message) {
                    errors.push(message);
                }
            }
        };
        for (path, file) in files
            .iter()
            .filter(|(path, _)| preserve(path) || blocked(root, path, unreadable))
        {
            for entry in &file.view.entries {
                if let Some(id) = &entry.id {
                    reserve(path, id);
                }
            }
        }
        for (path, entries) in &candidates {
            if preserve(path) || blocked(root, path, unreadable) {
                continue;
            }
            for id in entries
                .iter()
                .filter(|candidate| !candidate.valid)
                .filter_map(|candidate| candidate.entry.id.as_ref())
            {
                reserve(path, id);
            }
        }
        let mut invalid_tags = HashSet::new();
        let mut moves: Vec<(PathBuf, PathBuf, Vec<ViewEntry>)> = Vec::new();
        let mut updates = BTreeMap::new();
        let created = view::creation_time();
        for (path, entries) in candidates {
            if preserve(&path) || blocked(root, &path, unreadable) {
                continue;
            }
            let stored = files
                .get(&path)
                .ok_or_else(|| io::Error::other("missing source view"))?;
            let mut next = ViewFile::default();
            let mut insert = Vec::new();
            for (old, candidate) in stored.view.entries.iter().zip(entries) {
                if !candidate.valid {
                    if tags::is_tag_file(&path) {
                        invalid_tags.extend([path.clone(), candidate.destination]);
                    }
                    next.entries.push(old.clone());
                    continue;
                }
                let duplicate = old
                    .id
                    .as_ref()
                    .and_then(|id| match owners.entry(id.clone()) {
                        Entry::Occupied(first) => Some(first.get().clone()),
                        Entry::Vacant(slot) => {
                            slot.insert(path.clone());
                            None
                        }
                    });
                let mut entry = candidate.entry;
                let new_id = entry.id.is_none() || duplicate.is_some();
                if new_id {
                    if let Some(first) = duplicate {
                        warnings.push(format!(
                            "duplicate entry {} in {} and {}; assigned a new ID in the latter",
                            entry.id.as_deref().unwrap_or_default(),
                            root.join(first).display(),
                            root.join(&path).display()
                        ));
                    }
                    entry.id = Some(view::fresh_id(&mut used));
                }
                entry.created.get_or_insert_with(|| created.clone());
                if candidate.destination != path
                    && !preserve(&candidate.destination)
                    && !blocked(root, &candidate.destination, unreadable)
                {
                    if let Some((from, to, group)) = moves.last_mut()
                        && from == &path
                        && to == &candidate.destination
                    {
                        group.push(entry.clone());
                    } else {
                        moves.push((path.clone(), candidate.destination, vec![entry.clone()]));
                    }
                }
                if new_id {
                    insert.push(entry);
                } else {
                    next.entries.push(entry);
                }
            }
            files::merge_entries(&mut next, insert);
            if next != stored.view || next.entries.is_empty() {
                updates.insert(path, next);
            }
        }
        let mut plan = Self {
            updates,
            moves: Vec::new(),
            invalid_tags,
        };
        let mut latest = BTreeMap::<PathBuf, usize>::new();
        for (from, to, entries) in moves {
            let current = |path: &Path| {
                latest
                    .get(path)
                    .map(|&i| {
                        let previous = &plan.moves[i];
                        if previous.source == path {
                            &previous.remaining
                        } else {
                            &previous.merged
                        }
                    })
                    .or_else(|| plan.updates.get(path))
                    .or_else(|| files.get(path).map(|stored| &stored.view))
            };
            let batch = files::Batch::prepare(&from, &to, current(&from), current(&to), entries)?;
            latest.insert(from, plan.moves.len());
            latest.insert(to, plan.moves.len());
            plan.moves.push(batch);
        }
        Ok(plan)
    }

    fn writes(&self) -> impl Iterator<Item = (&Path, &ViewFile)> {
        self.updates
            .iter()
            .map(|(path, view)| (path.as_path(), view))
            .chain(self.moves.iter().flat_map(|batch| {
                [
                    (batch.destination.as_path(), &batch.merged),
                    (batch.source.as_path(), &batch.remaining),
                ]
            }))
    }

    pub(super) fn checked_results(&self, limit: usize) -> io::Result<BTreeMap<&Path, &ViewFile>> {
        let mut final_views = BTreeMap::new();
        for (path, view) in self.writes() {
            let text = files::serialize(view, limit)
                .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))?;
            parse_view(path, text.as_bytes())
                .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))?;
            final_views.insert(path, view);
        }
        Ok(final_views)
    }

    pub(super) fn publish(
        self,
        root: &Path,
        files: &mut Files,
        unreadable: &mut HashSet<PathBuf>,
        errors: &mut Vec<String>,
    ) -> HashSet<PathBuf> {
        for (path, next) in self.updates {
            if blocked(root, &path, unreadable) {
                continue;
            }
            let result = files
                .get_mut(&path)
                .ok_or_else(|| io::Error::other("missing source view"))
                .and_then(|stored| stored.save(root, &path, next));
            if let Err(err) = result {
                errors.push(format!("{}: {err}", root.join(&path).display()));
                unreadable.insert(path);
            }
        }
        for batch in self.moves {
            let source = batch.source.clone();
            let destination = batch.destination.clone();
            if blocked(root, &source, unreadable) || blocked(root, &destination, unreadable) {
                unreadable.extend([source, destination]);
                continue;
            }
            if let Err(err) = batch.publish(root, files) {
                errors.push(format!(
                    "move from {} to {}: {err}",
                    source.display(),
                    destination.display()
                ));
                unreadable.extend([source, destination]);
            }
        }
        self.invalid_tags
    }
}
