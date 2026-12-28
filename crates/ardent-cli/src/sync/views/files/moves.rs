//! A receipt survives cache deletion between destination publication and source removal.
use std::collections::{BTreeMap, HashSet, btree_map::Entry};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use ardent_core::view::{ViewEntry, ViewFile};
use ardent_core::{layout, structure, yaml};
use ardent_format::MAX_SOURCE_BYTES;
use serde::{Deserialize, Serialize};

use super::destination::Observation;
use super::{Destination, Files, Stored, parse_view, read_regular, serialize};

const RECEIPTS: &str = ".view-moves";
const LEGACY: &str = "cache/view-move.yaml";

#[derive(Deserialize, Serialize)]
struct Move {
    schema: u32,
    source: PathBuf,
    destination: PathBuf,
    entry: String,
}

impl Move {
    fn read(bytes: &[u8]) -> io::Result<Self> {
        let movement: Self = yaml::read(std::str::from_utf8(bytes).map_err(io::Error::other)?, 1)
            .map_err(io::Error::other)?;
        for path in [&movement.source, &movement.destination] {
            if !path.starts_with("views")
                || path.components().count() < 3
                || path
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_)))
                || path.extension().is_none_or(|ext| ext != "yaml")
            {
                return Err(io::Error::other("invalid stored view path in pending move"));
            }
        }
        Ok(movement)
    }

    fn recorded_entry<'a>(&self, view: &'a ViewFile) -> io::Result<Option<&'a ViewEntry>> {
        for entry in &view.entries {
            if structure::content_hash(yaml::to_string(entry)?.as_bytes()) == self.entry {
                return Ok(Some(entry));
            }
        }
        Ok(None)
    }

    fn confirmed_copy<'a>(
        &self,
        source: &'a ViewFile,
        target: &ViewFile,
    ) -> io::Result<Option<&'a ViewEntry>> {
        let conflict = |id: &str| {
            io::Error::other(format!(
                "Cannot finish moving entry {id}. Keep the intended copy in one view and run ardent sync."
            ))
        };
        let original = self.recorded_entry(source)?;
        let (entry, other) = if let Some(entry) = original {
            (entry, target)
        } else if let Some(entry) = self.recorded_entry(target)? {
            (entry, source)
        } else {
            // The receipt has only a digest. If both copies changed, no shared ID is safe to reassign.
            let ids: HashSet<_> = source
                .entries
                .iter()
                .filter_map(|e| e.id.as_deref())
                .collect();
            if target
                .entries
                .iter()
                .filter_map(|e| e.id.as_deref())
                .any(|id| ids.contains(id))
            {
                return Err(io::Error::other(
                    "Neither view contains the recorded version. Compare the two views and run ardent sync after resolving the conflict.",
                ));
            }
            return Ok(None);
        };
        if let Some(id) = &entry.id
            && other
                .entries
                .iter()
                .any(|peer| peer.id == entry.id && peer != entry)
        {
            return Err(conflict(id));
        }
        Ok(original.filter(|entry| target.entries.contains(entry)))
    }

    fn record(&self, root: &Path) -> io::Result<PathBuf> {
        let text = yaml::to_string(self)?;
        let digest = structure::content_hash(text.as_bytes());
        let path = Path::new(RECEIPTS).join(format!("{digest}.yaml"));
        match layout::create_shared_dir(&root.join(RECEIPTS)) {
            Ok(()) => layout::sync_dir(root)?,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
        match read_regular(root, &path) {
            Ok(bytes) if bytes == text.as_bytes() => return Ok(path),
            Ok(_) => {
                return Err(io::Error::other(format!(
                    "move receipt {} changed",
                    path.display()
                )));
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
        layout::write_atomic_with(root, &path, text.as_bytes(), layout::shared_temp_file)?;
        Ok(path)
    }
}

/// A complete view can move in one rename when no destination entries need merging.
pub(in crate::sync::views) fn move_whole_view(
    root: &Path,
    files: &mut Files,
    source: &Path,
    destination: &Path,
    count: usize,
) -> io::Result<bool> {
    let Some(stored) = files.get(source) else {
        return Ok(false);
    };
    if count < 2
        || files.contains_key(destination)
        || stored.view.entries.len() != count
        || !stored.view.entries.is_sorted_by(|a, b| a.id <= b.id)
    {
        return Ok(false);
    }
    let missing = || io::Error::other("invalid view path");
    let from = source.parent().ok_or_else(missing)?;
    let to = destination.parent().ok_or_else(missing)?;
    let name = source.file_name().ok_or_else(missing)?;
    let new_name = destination.file_name().ok_or_else(missing)?;
    let parents = super::view_parents(root, source)?;
    let dir = layout::create_dir(root, to.to_str().ok_or_else(missing)?)?;
    let published = layout::PublishedDirectory::capture(&dir)?;
    let old = super::Directory::open(root, from)?;
    let new = super::Directory::open(root, to)?;
    if old.require_same_mount(&new).is_err() {
        return Ok(false);
    }
    let file = old.open_entry(name)?;
    stored.check_revision(root, source)?;
    if let Err(error) = old.move_noreplace(name, &new, new_name, &file) {
        if error.kind() == io::ErrorKind::Unsupported {
            return Ok(false);
        }
        return Err(error);
    }
    if let Err(error) = stored.check_revision(root, destination) {
        if let Err(restore) = new.move_noreplace(new_name, &old, name, &file) {
            return Err(io::Error::other(layout::RecoveryRequired(format!(
                "{error}. Could not restore {} from {}. {restore}",
                source.display(),
                destination.display()
            ))));
        }
        return Err(error);
    }
    drop(old);
    let moved = files.remove(source).ok_or_else(missing)?;
    files.insert(destination.to_owned(), moved);
    published.sync()?;
    super::clean_parents(root, source, parents)?;
    Ok(true)
}

type Arrival = (PathBuf, ViewEntry);
type Arrivals = BTreeMap<PathBuf, Vec<Arrival>>;

#[derive(Default)]
pub(in crate::sync::views) struct Batch {
    arrivals: Arrivals,
    merged: BTreeMap<PathBuf, ViewFile>,
    remaining: BTreeMap<PathBuf, ViewFile>,
}

impl Batch {
    // Independent sets can still finish if a different move encounters a conflict.
    pub(in crate::sync::views) fn prepare(
        files: &Files,
        updates: &BTreeMap<PathBuf, ViewFile>,
        mut arrivals: Arrivals,
    ) -> io::Result<Vec<Self>> {
        let mut neighbors = BTreeMap::<PathBuf, Vec<PathBuf>>::new();
        for (destination, entries) in &arrivals {
            for (source, _) in entries {
                neighbors
                    .entry(source.clone())
                    .or_default()
                    .push(destination.clone());
                neighbors
                    .entry(destination.clone())
                    .or_default()
                    .push(source.clone());
            }
        }
        let mut groups = Vec::new();
        while let Some(first) = neighbors.keys().next().cloned() {
            let mut queue = vec![first];
            let mut batch = Self::default();
            while let Some(path) = queue.pop() {
                if let Some(paths) = neighbors.remove(&path) {
                    queue.extend(paths);
                    if let Some(entries) = arrivals.remove(&path) {
                        batch.arrivals.insert(path, entries);
                    }
                }
            }
            batch.resolve(files, updates)?;
            groups.push(batch);
        }
        Ok(groups)
    }

    fn resolve(&mut self, files: &Files, updates: &BTreeMap<PathBuf, ViewFile>) -> io::Result<()> {
        let current = |path: &Path| {
            updates
                .get(path)
                .or_else(|| files.get(path).map(|stored| &stored.view))
        };
        let mut outgoing = BTreeMap::<&Path, Vec<&ViewEntry>>::new();
        for (path, entries) in &self.arrivals {
            let mut merged = current(path).cloned().unwrap_or_default();
            for (source, entry) in entries {
                outgoing.entry(source).or_default().push(entry);
            }
            super::merge_entries(
                &mut merged,
                entries.iter().map(|(_, entry)| entry.clone()).collect(),
            );
            self.merged.insert(path.clone(), merged);
        }
        for (source, entries) in outgoing {
            let original = self
                .merged
                .get(source)
                .or_else(|| current(source))
                .ok_or_else(|| io::Error::other("missing source view"))?;
            self.remaining
                .insert(source.to_owned(), without_entries(original, &entries)?);
        }
        Ok(())
    }

    pub(in crate::sync::views) fn writes(&self) -> impl Iterator<Item = (&Path, &ViewFile)> {
        self.merged
            .iter()
            .chain(&self.remaining)
            .map(|(path, view)| (path.as_path(), view))
    }

    pub(in crate::sync::views) fn arrivals(
        &self,
    ) -> impl Iterator<Item = (&Path, Option<&ViewFile>, &[Arrival])> {
        self.arrivals.iter().map(|(path, entries)| {
            let intermediate = self
                .remaining
                .contains_key(path)
                .then(|| &self.merged[path]);
            (path.as_path(), intermediate, entries.as_slice())
        })
    }

    pub(in crate::sync::views) fn publish(
        self,
        root: &Path,
        files: &mut Files,
        limit: usize,
    ) -> io::Result<()> {
        if self.arrivals.len() == 1
            && self.remaining.len() == 1
            && let Some((destination, entries)) = self.arrivals.first_key_value()
            && let Some((source, _)) = self.remaining.first_key_value()
            && move_whole_view(root, files, source, destination, entries.len())?
        {
            return Ok(());
        }
        // A file can be both a source and a destination. Save every arrival before removing originals.
        let mut receipts = Vec::new();
        let mut targets = BTreeMap::<&Path, HashSet<&Path>>::new();
        for (destination, view) in self.merged {
            let (path, entries) = self
                .arrivals
                .get_key_value(&destination)
                .ok_or_else(|| io::Error::other("missing incoming entries"))?;
            let (first, _) = entries
                .first()
                .ok_or_else(|| io::Error::other("empty move"))?;
            let text = serialize(&view, limit)?;
            parse_view(path, text.as_bytes())?;
            let target = files.entry(destination).or_default();
            target.check_revision(root, path)?;
            for (source, entry) in entries {
                targets.entry(source).or_default().insert(path);
                let movement = Move {
                    schema: 1,
                    source: source.clone(),
                    destination: path.clone(),
                    entry: structure::content_hash(yaml::to_string(entry)?.as_bytes()),
                };
                receipts.push((movement.record(root)?, source.as_path(), path.as_path()));
            }
            target.publish(root, path, view, first, &text, &[])?;
        }
        for (source, remaining) in self.remaining {
            let destinations = targets
                .remove(source.as_path())
                .ok_or_else(|| io::Error::other("missing move destinations"))?;
            save_remaining(root, files, &source, remaining, destinations, limit)?;
        }
        // Each view can participate in many moves. Read its final bytes only once.
        let mut published = BTreeMap::new();
        for (receipt, source, destination) in receipts {
            for path in [source, destination] {
                if let Entry::Vacant(slot) = published.entry(path) {
                    slot.insert(Observation::published(root, path, files)?);
                }
            }
            remove_receipt(root, &receipt, &published[source], &published[destination])?;
        }
        layout::sync_dir(&root.join(RECEIPTS))
    }
}

fn save_remaining<'a>(
    root: &Path,
    files: &mut Files,
    source: &Path,
    remaining: ViewFile,
    destinations: impl IntoIterator<Item = &'a Path>,
    limit: usize,
) -> io::Result<()> {
    let mut published = Vec::new();
    for path in destinations {
        let digest = files
            .get(path)
            .and_then(|stored| stored.digest.clone())
            .ok_or_else(|| super::conflict(path))?;
        published.push(Destination::revision(path, digest));
    }
    let text = serialize(&remaining, limit)?;
    files
        .get_mut(source)
        .ok_or_else(|| io::Error::other("missing source view"))?
        .publish(root, source, remaining, source, &text, &published)
}

#[cfg(test)]
pub(super) fn move_entries(
    root: &Path,
    files: &mut Files,
    source: &Path,
    destination: &Path,
    entries: &[&ViewEntry],
) -> io::Result<()> {
    move_with_limit(root, files, source, destination, entries, MAX_SOURCE_BYTES)
}

#[cfg(test)]
pub(super) fn move_with_limit(
    root: &Path,
    files: &mut Files,
    source: &Path,
    destination: &Path,
    entries: &[&ViewEntry],
    limit: usize,
) -> io::Result<()> {
    let arrivals = [(
        destination.to_owned(),
        entries
            .iter()
            .map(|&entry| (source.to_owned(), entry.clone()))
            .collect(),
    )]
    .into();
    for batch in Batch::prepare(files, &BTreeMap::new(), arrivals)? {
        batch.publish(root, files, limit)?;
    }
    Ok(())
}

fn without_entries(original: &ViewFile, entries: &[&ViewEntry]) -> io::Result<ViewFile> {
    let mut pending: BTreeMap<_, _> = entries.iter().map(|&entry| (&entry.id, entry)).collect();
    let mut view = original.clone();
    view.entries.retain(|entry| {
        if pending.get(&entry.id) == Some(&entry) {
            pending.remove(&entry.id);
            return false;
        }
        true
    });
    if !pending.is_empty() {
        return Err(io::Error::other("source entry changed during move"));
    }
    Ok(view)
}

#[cfg(test)]
type CleanupHook = Box<dyn FnOnce() -> io::Result<()>>;

#[cfg(test)]
thread_local! {
    static BEFORE_CLEAR: std::cell::Cell<Option<CleanupHook>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(super) fn before_clear(hook: impl FnOnce() -> io::Result<()> + 'static) {
    BEFORE_CLEAR.set(Some(Box::new(hook)));
}

fn remove_receipt(
    root: &Path,
    receipt: &Path,
    source: &Observation<'_>,
    destination: &Observation<'_>,
) -> io::Result<()> {
    #[cfg(test)]
    if let Some(hook) = BEFORE_CLEAR.take() {
        hook()?;
    }
    source.recheck(root)?;
    destination.recheck(root)?;
    fs::remove_file(root.join(receipt))
}

fn legacy_move(root: &Path) -> io::Result<Option<Move>> {
    match read_regular(root, Path::new(LEGACY)) {
        Ok(bytes) => Move::read(&bytes).map(Some),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn visit_receipts(
    root: &Path,
    mut visit: impl FnMut(&Path, Move) -> io::Result<()>,
) -> io::Result<()> {
    let dir = root.join(RECEIPTS);
    match dir.symlink_metadata() {
        Ok(meta) if meta.is_dir() => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Ok(_) => {
            return Err(io::Error::other(format!(
                "{} must be a directory",
                dir.display()
            )));
        }
        Err(err) => return Err(err),
    }
    for item in fs::read_dir(dir)? {
        let path = Path::new(RECEIPTS).join(item?.file_name());
        if path.extension().is_some_and(|ext| ext == "yaml")
            && path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            visit(&path, Move::read(&read_regular(root, &path)?)?)?;
        }
    }
    Ok(())
}

/// A property save must leave both ends of a pending move available for sync to recover.
pub(in crate::sync::views) fn pending_endpoints(root: &Path) -> io::Result<HashSet<PathBuf>> {
    let mut endpoints = HashSet::new();
    if let Some(movement) = legacy_move(root)? {
        endpoints.extend([movement.source, movement.destination]);
    }
    visit_receipts(root, |_, movement| {
        endpoints.extend([movement.source, movement.destination]);
        Ok(())
    })?;
    Ok(endpoints)
}

/// Recover each transaction independently. A bad endpoint freezes only that pair of view files.
pub(in crate::sync::views) fn recover(
    root: &Path,
    errors: &mut Vec<String>,
    preserve: impl Fn(&Path) -> bool,
) -> io::Result<HashSet<PathBuf>> {
    if let Some(movement) = legacy_move(root)? {
        movement.record(root)?;
        fs::remove_file(root.join(LEGACY))?;
        layout::sync_dir(&root.join("cache"))?;
    }
    let mut blocked = HashSet::new();
    visit_receipts(root, |path, movement| {
        if preserve(&movement.source) || preserve(&movement.destination) {
            blocked.extend([movement.source, movement.destination]);
            return Ok(());
        }
        let result = recover_one(root, path, &movement);
        if let Err(err) = result {
            errors.push(format!(
                "move from {} to {}: {err}",
                movement.source.display(),
                movement.destination.display()
            ));
            blocked.extend([movement.source, movement.destination]);
        }
        Ok(())
    })?;
    match fs::remove_dir(root.join(RECEIPTS)) {
        Ok(()) => layout::sync_dir(root)?,
        Err(err)
            if matches!(
                err.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
            ) => {}
        Err(err) => return Err(err),
    }
    Ok(blocked)
}

fn load_endpoint<'a>(
    root: &Path,
    path: &'a Path,
    files: &mut Files,
) -> io::Result<Observation<'a>> {
    let (observed, bytes) = Observation::read(root, path)?;
    if let Some(bytes) = bytes {
        files.insert(
            path.to_owned(),
            Stored {
                view: parse_view(path, &bytes)?,
                digest: Some(structure::content_hash(&bytes)),
            },
        );
    }
    Ok(observed)
}

fn recover_one(root: &Path, receipt: &Path, movement: &Move) -> io::Result<()> {
    let mut files = Files::new();
    let mut source = load_endpoint(root, &movement.source, &mut files)?;
    let destination = load_endpoint(root, &movement.destination, &mut files)?;
    if let Some(next) = movement.remaining(root, &files)? {
        save_remaining(
            root,
            &mut files,
            &movement.source,
            next,
            [movement.destination.as_path()],
            MAX_SOURCE_BYTES,
        )?;
        source = Observation::published(root, &movement.source, &files)?;
    }
    remove_receipt(root, receipt, &source, &destination)?;
    layout::sync_dir(&root.join(RECEIPTS))
}

impl Move {
    fn remaining(&self, root: &Path, files: &Files) -> io::Result<Option<ViewFile>> {
        let (Some(source), Some(target)) = (files.get(&self.source), files.get(&self.destination))
        else {
            return Ok(None);
        };
        if self.source == self.destination
            || same_file::is_same_file(root.join(&self.source), root.join(&self.destination))?
        {
            return Ok(None);
        }
        self.confirmed_copy(&source.view, &target.view)?
            .map(|entry| without_entries(&source.view, &[entry]))
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::views::files::tests::{DESTINATION, ENTRY, SOURCE};

    #[test]
    fn ambiguous_move_never_blames_another_receipt_in_either_order() -> io::Result<()> {
        for conflicted_first in [true, false] {
            let dir = tempfile::tempdir()?;
            let root = dir.path();
            let source = Path::new(SOURCE);
            let mut view = parse_view(source, ENTRY.as_bytes())?;
            let mut second = view.entries[0].clone();
            second.id = Some("9n2m9qx7td".into());
            view.entries.push(second);
            let record = |entry: &ViewEntry| -> io::Result<_> {
                let movement = Move {
                    schema: 1,
                    source: SOURCE.into(),
                    destination: DESTINATION.into(),
                    entry: structure::content_hash(yaml::to_string(entry)?.as_bytes()),
                };
                Ok((movement.record(root)?, movement))
            };
            let clean = record(&view.entries[0])?;
            let changed = record(&view.entries[1])?;
            for (path, date) in [(SOURCE, "2027-01-01"), (DESTINATION, "2028-01-01")] {
                view.entries[1].created = Some(format!("{date}T00:00:00Z"));
                layout::write_atomic(root, path, yaml::to_string(&view)?.as_bytes())?;
            }
            let order = if conflicted_first {
                [&changed, &clean]
            } else {
                [&clean, &changed]
            };
            for (path, movement) in order {
                let result = recover_one(root, path, movement);
                if path == &changed.0 {
                    let error = result.expect_err("neither version matches");
                    assert!(!error.to_string().contains("4k2m9qx7tb"), "{error}");
                    assert!(error.to_string().contains("Neither view"), "{error}");
                } else {
                    result?;
                }
            }
            assert!(root.join(changed.0).exists() && !root.join(clean.0).exists());
            assert!(!fs::read_to_string(root.join(SOURCE))?.contains("4k2m9qx7tb"));
            assert!(fs::read_to_string(root.join(DESTINATION))?.contains("4k2m9qx7tb"));
        }
        Ok(())
    }
}
