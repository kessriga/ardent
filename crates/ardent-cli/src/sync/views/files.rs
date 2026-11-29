use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::layout;
use ardent_core::structure;
use ardent_core::view::{ViewEntry, ViewFile};
use ardent_core::yaml;
use serde::{Deserialize, Serialize};

use super::{parse, read_regular};
use crate::sync::CacheNames;

#[derive(Default)]
pub(super) struct Stored {
    pub view: ViewFile,
    pub digest: Option<String>,
}

pub(super) type Files = BTreeMap<PathBuf, Stored>;

pub(super) fn discover(
    root: &Path,
    mut names: CacheNames<'_>,
    errors: &mut Vec<String>,
) -> io::Result<(Files, HashSet<PathBuf>)> {
    let mut unreadable = HashSet::new();
    let mut files = Files::new();
    let base = root.join("views");
    match base.symlink_metadata() {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok((files, unreadable)),
        Ok(meta) if !meta.is_dir() => {
            return Err(io::Error::other(format!(
                "{} must be a directory",
                base.display()
            )));
        }
        result => {
            result?;
        }
    }
    let mut dirs = vec![PathBuf::from("views")];
    while let Some(relative) = dirs.pop() {
        let dir = root.join(&relative);
        let mut children = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            children.push((entry.file_type()?, entry.path()));
        }
        let source = relative.strip_prefix("views").map_err(io::Error::other)?;
        names.align(
            &dir,
            &source
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/"),
            &mut children,
        )?;
        for (kind, path) in children {
            let relative = path.strip_prefix(root).map_err(io::Error::other)?;
            if kind.is_dir() {
                dirs.push(relative.to_owned());
            } else if !source.as_os_str().is_empty()
                && relative.extension().is_some_and(|ext| ext == "yaml")
            {
                match read_regular(root, relative).and_then(|bytes| {
                    Ok(Stored {
                        view: parse(&bytes)?,
                        digest: Some(structure::content_hash(&bytes)),
                    })
                }) {
                    Ok(stored) => {
                        files.insert(relative.to_owned(), stored);
                    }
                    Err(err) => {
                        unreadable.insert(relative.to_owned());
                        errors.push(format!("{}: {err}", path.display()));
                    }
                }
            }
        }
    }
    Ok((files, unreadable))
}

impl Stored {
    /// Editors do not take Ardent's lock, so recheck their input before replacing it.
    pub fn save(&mut self, root: &Path, path: &Path, view: ViewFile) -> io::Result<()> {
        self.save_with_access(root, path, view, path)
    }

    fn check_revision(&self, root: &Path, path: &Path) -> io::Result<()> {
        let actual = match read_regular(root, path) {
            Ok(bytes) => Some(structure::content_hash(&bytes)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => return Err(err),
        };
        if actual != self.digest {
            return Err(io::Error::other(format!(
                "{} changed during sync",
                root.join(path).display()
            )));
        }
        Ok(())
    }

    fn save_with_access(
        &mut self,
        root: &Path,
        path: &Path,
        view: ViewFile,
        source: &Path,
    ) -> io::Result<()> {
        self.check_revision(root, path)?;
        if view.entries.is_empty() {
            if self.digest.is_some() {
                fs::remove_file(root.join(path))?;
                let mut parent = path.parent();
                while let Some(dir) = parent.filter(|p| *p != Path::new("views")) {
                    match fs::remove_dir(root.join(dir)) {
                        Ok(()) => parent = dir.parent(),
                        Err(err) if err.kind() == io::ErrorKind::DirectoryNotEmpty => break,
                        Err(err) => return Err(err),
                    }
                }
            }
            self.digest = None;
        } else {
            let text = yaml::to_string(&view)?;
            let reference = root.join(if self.digest.is_some() { path } else { source });
            layout::write_atomic_with(root, path, text.as_bytes(), |stage| {
                crate::update::prepare_access(stage, &reference).map_err(io::Error::other)
            })?;
            self.digest = Some(structure::content_hash(text.as_bytes()));
        }
        self.view = view;
        Ok(())
    }
}

const PENDING: &str = "cache/view-move.yaml";

/// Only finish a removal when both on-disk copies still match the entry saved by this move.
#[derive(Deserialize, Serialize)]
struct Move {
    schema: u32,
    source: PathBuf,
    destination: PathBuf,
    entry: String,
}

pub(super) fn move_entry(
    root: &Path,
    files: &mut Files,
    source: &Path,
    destination: &Path,
    entry: &ViewEntry,
) -> io::Result<()> {
    let pending = Move {
        schema: 1,
        source: source.to_owned(),
        destination: destination.to_owned(),
        entry: structure::content_hash(yaml::to_string(entry)?.as_bytes()),
    };
    let target = files.entry(destination.to_owned()).or_default();
    let mut view = target.view.clone();
    view.insert_by_id(entry.clone());
    target.check_revision(root, destination)?;
    layout::write_atomic(root, PENDING, yaml::to_string(&pending)?.as_bytes())?;
    target.save_with_access(root, destination, view, source)?;
    target.check_revision(root, destination)?;
    remove_entry(root, files, source, entry)?;
    fs::remove_file(root.join(PENDING))
}

fn remove_entry(
    root: &Path,
    files: &mut Files,
    source: &Path,
    entry: &ViewEntry,
) -> io::Result<()> {
    let stored = files
        .get_mut(source)
        .ok_or_else(|| io::Error::other("source view is missing"))?;
    let mut view = stored.view.clone();
    let index = view
        .entries
        .iter()
        .position(|e| e == entry)
        .ok_or_else(|| io::Error::other("source entry changed during move"))?;
    view.entries.remove(index);
    stored.save(root, source, view)
}

fn pending(root: &Path) -> io::Result<Option<Move>> {
    let bytes = match read_regular(root, Path::new(PENDING)) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    let movement: Move = yaml::read(std::str::from_utf8(&bytes).map_err(io::Error::other)?, 1)
        .map_err(io::Error::other)?;
    for path in [&movement.source, &movement.destination] {
        if !path.starts_with("views")
            || path.components().count() < 3
            || path
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
            || path.extension().is_none_or(|ext| ext != "yaml")
        {
            return Err(io::Error::other("invalid stored view path in pending move"));
        }
    }
    Ok(Some(movement))
}

/// Read both copies before aligning directory names with the current source spelling.
pub(super) fn recover(root: &Path) -> io::Result<()> {
    let Some(movement) = pending(root)? else {
        return Ok(());
    };
    let mut files = Files::new();
    for path in [&movement.source, &movement.destination] {
        match read_regular(root, path) {
            Ok(bytes) => {
                files.insert(
                    path.clone(),
                    Stored {
                        view: parse(&bytes)?,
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

fn finish(root: &Path, files: &mut Files, pending: Move) -> io::Result<()> {
    if pending.source != pending.destination
        && let (Some(source), Some(target)) =
            (files.get(&pending.source), files.get(&pending.destination))
    {
        target.check_revision(root, &pending.destination)?;
        if same_file::is_same_file(root.join(&pending.source), root.join(&pending.destination))? {
            return fs::remove_file(root.join(PENDING));
        }
        for entry in &source.view.entries {
            if structure::content_hash(yaml::to_string(entry)?.as_bytes()) == pending.entry
                && target.view.entries.contains(entry)
            {
                let entry = entry.clone();
                remove_entry(root, files, &pending.source, &entry)?;
                break;
            }
        }
    }
    fs::remove_file(root.join(PENDING))
}

#[cfg(test)]
mod tests;
