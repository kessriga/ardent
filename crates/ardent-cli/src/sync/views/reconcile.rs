//! Decide entry identities, ordering and file transitions before any view is written.
use std::collections::{BTreeMap, BTreeSet, HashSet, btree_map::Entry};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use super::{Candidates, Files, blocked, files, parse_view, resolve, tags};

use ardent_core::view::{self, ViewEntry, ViewFile};
use ardent_format::MAX_SOURCE_BYTES;
mod engine;
pub(super) use engine::{Engine, Goal, Heading, Resolution};

/// Reuse generated values when a hosted plan prepares an earlier step again.
#[derive(Clone, Debug, Default)]
pub(crate) struct EntryMetadata {
    ids: BTreeMap<PathBuf, BTreeMap<usize, String>>,
    created: Option<String>,
}

impl EntryMetadata {
    fn allocate(
        &mut self,
        path: &Path,
        slot: usize,
        revision: Option<&str>,
        used: &mut HashSet<String>,
    ) -> io::Result<String> {
        let ids = self.ids.entry(path.to_owned()).or_default();
        if let Some(id) = ids.get(&slot) {
            if !used.insert(id.clone()) {
                return Err(io::Error::other(format!(
                    "{}: reviewed entry ID {id} is now in use",
                    path.display()
                )));
            }
            return Ok(id.clone());
        }
        // The ID determines merge order, so a separate CLI process must replay it.
        let id = if let Some(revision) = revision {
            let mut seed = DefaultHasher::new();
            (path, revision, slot).hash(&mut seed);
            view::seeded_id(used, seed.finish())
        } else {
            view::fresh_id(used)
        };
        ids.insert(slot, id.clone());
        Ok(id)
    }
}

#[derive(Default)]
struct HeadingViews {
    affected: BTreeSet<PathBuf>,
    revisions: BTreeMap<PathBuf, (Option<String>, String)>,
}

#[derive(Default)]
pub(in crate::sync) struct Plan {
    updates: BTreeMap<PathBuf, ViewFile>,
    moves: Vec<files::Batch>,
    invalid_tags: HashSet<PathBuf>,
}

type Repairs = BTreeMap<PathBuf, BTreeMap<usize, PathBuf>>;

fn id_repairs(
    root: &Path,
    files: &Files,
    candidates: &Candidates,
    protected: impl Fn(&Path) -> bool,
    (errors, warnings): (&mut Vec<String>, &mut Vec<String>),
    mut heading: Option<&mut HeadingViews>,
) -> Repairs {
    // Entries that cannot be rewritten keep their IDs regardless of file order.
    let mut owners = BTreeMap::new();
    let mut reserve = |path: &Path, id: &str| {
        if let Some(first) = owners.insert(id.to_owned(), path.to_owned())
            && heading.is_none()
        {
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
    for (path, file) in files.iter().filter(|(path, _)| protected(path)) {
        for entry in &file.view.entries {
            if let Some(id) = &entry.id {
                reserve(path, id);
            }
        }
    }
    for (path, entries) in candidates {
        if protected(path) {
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
    // Decide ownership in schema order before narrowing a heading change to its files.
    let mut repairs = Repairs::new();
    let touched = heading.as_ref().map(|scope| {
        files
            .iter()
            .filter(|(path, _)| scope.affected.contains(*path))
            .flat_map(|(_, stored)| &stored.view.entries)
            .filter_map(|entry| entry.id.as_deref())
            .collect::<HashSet<_>>()
    });
    for (path, entries) in candidates {
        if protected(path) {
            continue;
        }
        for (slot, candidate) in entries.iter().enumerate().filter(|(_, c)| c.valid) {
            let Some(id) = &candidate.entry.id else {
                continue;
            };
            if touched
                .as_ref()
                .is_some_and(|ids| !ids.contains(id.as_str()))
            {
                continue;
            }
            match owners.entry(id.clone()) {
                Entry::Vacant(owner) => {
                    owner.insert(path.clone());
                }
                Entry::Occupied(owner) => {
                    if let Some(scope) = &mut heading {
                        scope.affected.insert(path.clone());
                    }
                    repairs
                        .entry(path.clone())
                        .or_default()
                        .insert(slot, owner.get().clone());
                    warnings.push(format!(
                        "duplicate entry {id} in {} and {}; assigned a new ID in the latter",
                        root.join(owner.get()).display(),
                        root.join(path).display()
                    ));
                }
            }
        }
    }
    repairs
}

impl HeadingViews {
    fn bind(&mut self, candidates: &Candidates, repairs: &Repairs) -> io::Result<()> {
        for path in self.affected.iter() {
            self.revisions.insert(path.clone(), (None, String::new()));
        }
        // Bind every ID replacement and its original owner, excluding fresh random values.
        for (path, entries) in candidates
            .iter()
            .filter(|(path, _)| self.affected.contains(path))
        {
            let mut digest = blake3::Hasher::new();
            serde_json::to_writer(&mut digest, &repairs.get(path))?;
            for (slot, candidate) in entries.iter().enumerate().filter(|(_, c)| c.selected) {
                serde_json::to_writer(
                    &mut digest,
                    &(slot, &candidate.entry, &candidate.destination),
                )?;
            }
            self.revisions
                .insert(path.clone(), (None, digest.finalize().to_hex().to_string()));
        }
        Ok(())
    }
}

impl Plan {
    #[cfg(test)]
    pub(super) fn from_candidates(files: &Files, candidates: Candidates) -> io::Result<Self> {
        Self::prepare(
            Path::new("."),
            files,
            &candidates,
            |_| false,
            (&mut Vec::new(), &mut Vec::new()),
            &mut EntryMetadata::default(),
            None,
        )
    }

    fn prepare(
        root: &Path,
        files: &Files,
        candidates: &Candidates,
        protected: impl Fn(&Path) -> bool,
        diagnostics: (&mut Vec<String>, &mut Vec<String>),
        metadata: &mut EntryMetadata,
        mut heading: Option<&mut HeadingViews>,
    ) -> io::Result<Self> {
        let repairs = id_repairs(
            root,
            files,
            candidates,
            &protected,
            diagnostics,
            heading.as_deref_mut(),
        );
        if let Some(scope) = &mut heading {
            scope.bind(candidates, &repairs)?;
        }
        let mut used = files
            .values()
            .flat_map(|file| file.view.entries.iter().filter_map(|e| e.id.clone()))
            .collect::<HashSet<_>>();
        let mut invalid_tags = HashSet::new();
        let mut moves = BTreeMap::<PathBuf, Vec<(PathBuf, ViewEntry)>>::new();
        let mut updates = BTreeMap::new();
        for (path, entries) in candidates {
            if protected(path)
                || heading
                    .as_ref()
                    .is_some_and(|scope| !scope.affected.contains(path))
            {
                continue;
            }
            let stored = files
                .get(path)
                .ok_or_else(|| io::Error::other("missing source view"))?;
            let mut next = ViewFile::default();
            let mut insert = Vec::new();
            for (slot, (old, candidate)) in stored.view.entries.iter().zip(entries).enumerate() {
                if !candidate.valid {
                    if tags::is_tag_file(path) {
                        invalid_tags.extend([path.clone(), candidate.destination.clone()]);
                    }
                    next.entries.push(old.clone());
                    continue;
                }
                let (input, destination) = if candidate.selected {
                    (&candidate.entry, &candidate.destination)
                } else {
                    (old, path)
                };
                let mut entry = input.clone();
                let new_id = entry.id.is_none()
                    || repairs
                        .get(path)
                        .is_some_and(|slots| slots.contains_key(&slot));
                if new_id {
                    let revision = heading.as_ref().and(stored.digest.as_deref());
                    entry.id = Some(metadata.allocate(path, slot, revision, &mut used)?);
                }
                entry.created.get_or_insert_with(|| {
                    metadata
                        .created
                        .get_or_insert_with(view::creation_time)
                        .clone()
                });
                if destination != path && !protected(destination) {
                    moves
                        .entry(destination.clone())
                        .or_default()
                        .push((path.clone(), entry.clone()));
                }
                if new_id {
                    insert.push(entry);
                } else {
                    next.entries.push(entry);
                }
            }
            files::merge_entries(&mut next, insert);
            if next != stored.view || next.entries.is_empty() {
                updates.insert(path.clone(), next);
            }
        }
        let moves = files::Batch::prepare(files, &updates, moves)?;
        Ok(Self {
            updates,
            moves,
            invalid_tags,
        })
    }

    fn writes(&self) -> impl Iterator<Item = (&Path, &ViewFile)> {
        self.updates
            .iter()
            .map(|(path, view)| (path.as_path(), view))
            .chain(self.moves.iter().flat_map(files::Batch::writes))
    }

    /// Overlay the planned writes in publication order, including both ends of a move.
    fn entries<'a>(
        &'a self,
        files: &'a Files,
        candidates: &'a Candidates,
    ) -> impl Iterator<Item = (&'a Path, &'a ViewEntry)> {
        // Preserved files still contribute their resolved references to the plugin snapshot.
        let mut layout = BTreeMap::new();
        for (path, entries) in candidates {
            let entries: Vec<_> = entries
                .iter()
                .zip(&files[path].view.entries)
                .map(|(candidate, old)| {
                    if candidate.selected {
                        &candidate.entry
                    } else {
                        old
                    }
                })
                .collect();
            layout.insert(path.as_path(), entries);
        }
        for (path, view) in self.writes() {
            layout.insert(path, view.entries.iter().collect());
        }
        let mut ordered: Vec<_> = layout.into_iter().collect();
        ordered.sort_by_cached_key(|(path, _)| resolve::file_order(path));
        ordered
            .into_iter()
            .flat_map(|(path, entries)| entries.into_iter().map(move |entry| (path, entry)))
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
            let paths: Vec<_> = batch.writes().map(|(p, _)| p.to_owned()).collect();
            if paths.iter().any(|path| blocked(root, path, unreadable)) {
                unreadable.extend(paths);
                continue;
            }
            if let Err(err) = batch.publish(root, files, MAX_SOURCE_BYTES) {
                errors.push(format!("move between views {paths:?}: {err}"));
                unreadable.extend(paths);
            }
        }
        self.invalid_tags
    }
}
