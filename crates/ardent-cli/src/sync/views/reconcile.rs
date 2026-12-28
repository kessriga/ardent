//! Decide entry identities, ordering and file transitions before any view is written.
use std::collections::{BTreeMap, BTreeSet, HashSet, btree_map::Entry};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use super::{Candidates, Files, blocked, files, parse_view, resolve, tags};

use ardent_core::view::{self, Anchor, Reference, ViewEntry, ViewFile};
use ardent_format::MAX_SOURCE_BYTES;
use serde::Serialize;
mod engine;
mod participation;
mod publication;
mod scope;
pub(super) use engine::{Engine, Heading, Project, Resolution};
pub(super) use participation::{Detail, HeadingScope, Participation};
pub(super) use publication::Publication;
use scope::HeadingViews;
pub(super) use scope::{Change, Reconciliation};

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
pub(in crate::sync) struct Plan {
    updates: BTreeMap<PathBuf, ViewFile>,
    moves: Vec<files::Batch>,
    invalid_tags: HashSet<PathBuf>,
}

pub(super) struct CheckedView<'a> {
    pub(super) view: &'a ViewFile,
    pub(super) text: String,
    merged: Option<String>,
}

type Slot = (PathBuf, usize);

#[derive(Serialize)]
struct IdOwner {
    file: PathBuf,
    slot: usize,
    anchor: Anchor,
}

#[derive(Default, Serialize)]
struct Repairs {
    keepers: BTreeMap<String, Vec<IdOwner>>,
    replacements: BTreeMap<PathBuf, BTreeSet<usize>>,
}

struct Originals<'a> {
    files: &'a Files,
    before: Option<&'a BTreeMap<PathBuf, ViewFile>>,
}

impl Originals<'_> {
    fn view<'a>(&'a self, path: &Path, fallback: &'a ViewFile) -> &'a ViewFile {
        self.before
            .and_then(|views| views.get(path))
            .unwrap_or(fallback)
    }

    fn references(&self) -> impl Iterator<Item = &Reference> {
        self.files
            .iter()
            .flat_map(|(path, file)| &self.view(path, &file.view).entries)
            .flat_map(|entry| &entry.refs)
    }

    fn owner(&self, (file, slot): &Slot) -> IdOwner {
        IdOwner {
            file: file.clone(),
            slot: *slot,
            anchor: self.anchor(file, *slot).clone(),
        }
    }

    fn anchor(&self, path: &Path, slot: usize) -> &Anchor {
        &self.view(path, &self.files[path].view).entries[slot].anchor
    }
}

fn id_repairs(
    root: &Path,
    originals: &Originals<'_>,
    candidates: &Candidates,
    protected: impl Fn(&Path) -> bool,
    (errors, warnings): (&mut Vec<String>, &mut Vec<String>),
    heading: Option<&mut HeadingViews>,
) -> Repairs {
    // Entries that cannot be rewritten keep their IDs regardless of file order.
    let relevant = |id: &str| {
        heading
            .as_ref()
            .is_none_or(|scope| scope.affected_ids.contains(id))
    };
    let mut owners = BTreeMap::<String, Vec<Slot>>::new();
    let mut reserve = |path: &Path, slot: usize, id: &str| {
        if relevant(id) {
            owners
                .entry(id.to_owned())
                .or_default()
                .push((path.to_owned(), slot));
        }
    };
    for (path, file) in originals.files.iter().filter(|(path, _)| protected(path)) {
        for (slot, entry) in file.view.entries.iter().enumerate() {
            if let Some(id) = &entry.id {
                reserve(path, slot, id);
            }
        }
    }
    for (path, entries) in candidates {
        if protected(path) {
            continue;
        }
        for (slot, candidate) in entries.iter().enumerate() {
            if !candidate.valid
                && let Some(id) = &candidate.entry.id
            {
                reserve(path, slot, id);
            }
        }
    }
    // Decide ownership in schema order before narrowing a heading change to its files.
    let mut repairs = Repairs::default();
    for (id, slots) in owners.iter().filter(|(_, slots)| slots.len() > 1) {
        let keepers: Vec<_> = slots.iter().map(|slot| originals.owner(slot)).collect();
        let conflicts = if heading.is_some() {
            &mut *warnings
        } else {
            &mut *errors
        };
        for keeper in &keepers {
            conflicts.push(format!(
                "duplicate entry {id} cannot be repaired while preserved by {} entry {} ({})",
                root.join(&keeper.file).display(),
                keeper.slot + 1,
                keeper.anchor.link.path
            ));
        }
        repairs.keepers.insert(id.clone(), keepers);
    }
    for (path, entries) in candidates {
        if protected(path) {
            continue;
        }
        for (slot, candidate) in entries.iter().enumerate().filter(|(_, c)| c.valid) {
            let Some(id) = &candidate.entry.id else {
                continue;
            };
            if !relevant(id) {
                continue;
            }
            match owners.entry(id.clone()) {
                Entry::Vacant(owner) => {
                    owner.insert(vec![(path.clone(), slot)]);
                }
                Entry::Occupied(owner) => {
                    let keepers = repairs.keepers.entry(id.clone()).or_insert_with(|| {
                        owner
                            .get()
                            .iter()
                            .map(|slot| originals.owner(slot))
                            .collect()
                    });
                    repairs
                        .replacements
                        .entry(path.clone())
                        .or_default()
                        .insert(slot);
                    let assignment = format!(
                        "Assigned a new ID to {} entry {} ({})",
                        root.join(path).display(),
                        slot + 1,
                        originals.anchor(path, slot).link.path
                    );
                    warnings.push(match keepers.as_slice() {
                        [keeper] => format!(
                            "duplicate entry {id} stays with {} entry {} ({}). {assignment}",
                            root.join(&keeper.file).display(),
                            keeper.slot + 1,
                            keeper.anchor.link.path
                        ),
                        _ => format!("duplicate entry {id}. {assignment}"),
                    });
                }
            }
        }
    }
    if let Some(scope) = heading {
        for path in repairs.replacements.keys() {
            scope.include(originals.files, path);
        }
    }
    repairs
}

impl Plan {
    #[cfg(test)]
    pub(super) fn from_candidates(files: &Files, candidates: Candidates) -> io::Result<Self> {
        Self::prepare(
            Path::new("."),
            Originals {
                files,
                before: None,
            },
            &candidates,
            |_| false,
            (&mut Vec::new(), &mut Vec::new()),
            &mut EntryMetadata::default(),
            None,
        )
    }

    fn prepare(
        root: &Path,
        originals: Originals<'_>,
        candidates: &Candidates,
        protected: impl Fn(&Path) -> bool,
        diagnostics: (&mut Vec<String>, &mut Vec<String>),
        metadata: &mut EntryMetadata,
        mut heading: Option<&mut HeadingViews>,
    ) -> io::Result<Self> {
        let files = originals.files;
        let repairs = id_repairs(
            root,
            &originals,
            candidates,
            &protected,
            diagnostics,
            heading.as_deref_mut(),
        );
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
                    .is_some_and(|scope| !scope.files.contains_key(path))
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
                    if let Some(scope) = &mut heading {
                        scope.record(path, old, path, slot);
                    }
                    next.entries.push(old.clone());
                    continue;
                }
                let (input, destination) = if heading
                    .as_ref()
                    .is_none_or(|scope| scope.participates(path, slot))
                {
                    (&candidate.entry, &candidate.destination)
                } else {
                    (old, path)
                };
                let mut entry = input.clone();
                let new_id = entry.id.is_none()
                    || repairs
                        .replacements
                        .get(path)
                        .is_some_and(|slots| slots.contains(&slot));
                if new_id {
                    let revision = originals.before.and(stored.digest.as_deref());
                    entry.id = Some(metadata.allocate(path, slot, revision, &mut used)?);
                }
                entry.created.get_or_insert_with(|| {
                    metadata
                        .created
                        .get_or_insert_with(view::creation_time)
                        .clone()
                });
                if let Some(scope) = &mut heading {
                    scope.record(destination, &entry, path, slot);
                }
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
        if let Some(scope) = heading {
            scope.repairs = repairs;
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
        files: Option<&'a Files>,
        candidates: &'a Candidates,
    ) -> impl Iterator<Item = (&'a Path, usize, &'a ViewEntry)> {
        let mut layout = BTreeMap::new();
        for (path, entries) in candidates {
            // Scoped edits leave entries outside the plan exactly as stored.
            let entries: Vec<_> = match files {
                Some(files) => files[path].view.entries.iter().collect(),
                None => entries.iter().map(|candidate| &candidate.entry).collect(),
            };
            layout.insert(path.as_path(), entries);
        }
        for (path, view) in self.writes() {
            layout.insert(path, view.entries.iter().collect());
        }
        let mut ordered: Vec<_> = layout.into_iter().collect();
        ordered.sort_by_cached_key(|(path, _)| resolve::file_order(path));
        ordered.into_iter().flat_map(|(path, entries)| {
            entries
                .into_iter()
                .enumerate()
                .map(move |(slot, entry)| (path, slot, entry))
        })
    }

    pub(super) fn checked_results(
        &self,
        limit: usize,
    ) -> io::Result<BTreeMap<&Path, CheckedView<'_>>> {
        let mut final_views = BTreeMap::<&Path, CheckedView<'_>>::new();
        let intermediate = self
            .moves
            .iter()
            .flat_map(files::Batch::arrivals)
            .filter_map(|(path, merged, _)| merged.map(|_| path))
            .collect::<BTreeSet<_>>();
        for (path, view) in self.writes() {
            let text = files::serialize(view, limit)
                .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))?;
            parse_view(path, text.as_bytes())
                .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))?;
            // A batch writes arrivals immediately before the final remainder for this path.
            let merged = final_views
                .remove(path)
                .filter(|_| intermediate.contains(path))
                .map(|previous| previous.text);
            final_views.insert(path, CheckedView { view, text, merged });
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
