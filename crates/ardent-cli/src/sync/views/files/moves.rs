//! A receipt survives cache deletion between destination publication and source removal.
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use ardent_core::view::{ViewEntry, ViewFile};
use ardent_core::{layout, structure, yaml};
use ardent_format::MAX_SOURCE_BYTES;
use serde::{Deserialize, Serialize};

use super::{Files, Stored, parse_view, read_regular, serialize};

const RECEIPTS: &str = ".view-moves";
const LEGACY: &str = "cache/view-move.yaml";

#[derive(Deserialize, Serialize)]
pub(super) struct Move {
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

pub(in crate::sync::views) struct Batch {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub remaining: ViewFile,
    pub merged: ViewFile,
    entries: Vec<ViewEntry>,
}

impl Batch {
    pub(in crate::sync::views) fn prepare(
        source: &Path,
        destination: &Path,
        original: Option<&ViewFile>,
        target: Option<&ViewFile>,
        entries: Vec<ViewEntry>,
    ) -> io::Result<Self> {
        let original = original.ok_or_else(|| io::Error::other("missing source view"))?;
        let remaining = without_entries(original, &entries.iter().collect::<Vec<_>>())?;
        let mut merged = target.cloned().unwrap_or_default();
        super::merge_entries(&mut merged, entries.clone());
        Ok(Self {
            source: source.into(),
            destination: destination.into(),
            remaining,
            merged,
            entries,
        })
    }

    pub(in crate::sync::views) fn publish(self, root: &Path, files: &mut Files) -> io::Result<()> {
        if move_whole_view(
            root,
            files,
            &self.source,
            &self.destination,
            self.entries.len(),
        )? {
            return Ok(());
        }
        self.publish_files(root, files, MAX_SOURCE_BYTES)
    }

    fn publish_files(self, root: &Path, files: &mut Files, limit: usize) -> io::Result<()> {
        let Self {
            source,
            destination,
            remaining,
            merged: view,
            entries,
        } = self;
        let (source, destination) = (source.as_path(), destination.as_path());
        let target = files.entry(destination.to_owned()).or_default();
        let entries = &entries;
        let text = serialize(&view, limit)?;
        parse_view(destination, text.as_bytes())?;
        target.check_revision(root, destination)?;
        // Each existing receipt can recover its own entry if either grouped write is interrupted.
        let mut receipts = Vec::with_capacity(entries.len());
        for entry in entries {
            let movement = Move {
                schema: 1,
                source: source.to_owned(),
                destination: destination.to_owned(),
                entry: structure::content_hash(yaml::to_string(entry)?.as_bytes()),
            };
            receipts.push(movement.record(root)?);
        }
        target.publish(root, destination, view, source, &text, || Ok(()))?;
        target.check_revision(root, destination)?;
        files
            .get_mut(source)
            .ok_or_else(|| io::Error::other("missing source view"))?
            .save(root, source, remaining)?;
        for receipt in receipts {
            fs::remove_file(root.join(receipt))?;
        }
        layout::sync_dir(&root.join(RECEIPTS))
    }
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
    Batch::prepare(
        source,
        destination,
        files.get(source).map(|s| &s.view),
        files.get(destination).map(|s| &s.view),
        entries.iter().copied().cloned().collect(),
    )?
    .publish_files(root, files, limit)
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

fn remove_receipt(root: &Path, receipt: &Path) -> io::Result<()> {
    fs::remove_file(root.join(receipt))?;
    layout::sync_dir(&root.join(RECEIPTS))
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
        let result = recover_one(root, &movement).and_then(|()| remove_receipt(root, path));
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

fn recover_one(root: &Path, movement: &Move) -> io::Result<()> {
    let mut files = Files::new();
    for path in [&movement.source, &movement.destination] {
        match read_regular(root, path) {
            Ok(bytes) => {
                files.insert(
                    path.clone(),
                    Stored {
                        view: parse_view(path, &bytes)?,
                        digest: Some(structure::content_hash(&bytes)),
                    },
                );
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
    }
    finish(root, &mut files, movement)
}

pub(super) fn finish(root: &Path, files: &mut Files, pending: &Move) -> io::Result<()> {
    if pending.source != pending.destination
        && let (Some(source), Some(target)) =
            (files.get(&pending.source), files.get(&pending.destination))
    {
        target.check_revision(root, &pending.destination)?;
        if same_file::is_same_file(root.join(&pending.source), root.join(&pending.destination))? {
            return Ok(());
        }
        for entry in &source.view.entries {
            if structure::content_hash(yaml::to_string(entry)?.as_bytes()) == pending.entry
                && target.view.entries.contains(entry)
            {
                let next = without_entries(&source.view, &[entry])?;
                files
                    .get_mut(&pending.source)
                    .ok_or_else(|| io::Error::other("missing source view"))?
                    .save(root, &pending.source, next)?;
                break;
            }
        }
    }
    Ok(())
}
