use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::staging::Stage;
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::structure;
use ardent_core::view::{ViewEntry, ViewFile};
use ardent_core::yaml;
use ardent_format::MAX_SOURCE_BYTES;

#[cfg(test)]
use super::parse;
use super::{parse_view, read_regular};
use crate::sync::{
    CacheNames,
    source_insertion::{Directory, Target},
};

#[derive(Default)]
pub(super) struct Stored {
    pub view: ViewFile,
    pub digest: Option<String>,
}

pub(super) type Files = BTreeMap<PathBuf, Stored>;

pub(super) fn discover(
    root: &Path,
    names: CacheNames<'_>,
    errors: &mut Vec<String>,
) -> io::Result<(Files, HashSet<PathBuf>)> {
    discover_matching(root, names, errors, |_| true)
}

pub(super) fn discover_matching(
    root: &Path,
    names: CacheNames<'_>,
    errors: &mut Vec<String>,
    include: impl Fn(&Path) -> bool,
) -> io::Result<(Files, HashSet<PathBuf>)> {
    let mut files = Files::new();
    let unreadable = visit(root, names, errors, |relative| {
        if include(relative) {
            let bytes = read_regular(root, relative)?;
            files.insert(
                relative.to_owned(),
                Stored {
                    view: parse_view(relative, &bytes)?,
                    digest: Some(structure::content_hash(&bytes)),
                },
            );
        }
        Ok(())
    })?;
    Ok((files, unreadable))
}

pub(super) fn visit(
    root: &Path,
    mut names: CacheNames<'_>,
    errors: &mut Vec<String>,
    mut visit_file: impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<HashSet<PathBuf>> {
    let mut unreadable = HashSet::new();
    let base = root.join("views");
    match base.symlink_metadata() {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(unreadable),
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
        let source = relative.strip_prefix("views").map_err(io::Error::other)?;
        let children = fs::read_dir(&dir).and_then(|entries| {
            let mut children = Vec::new();
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(err) => {
                        errors.push(format!("{}: {err}", dir.display()));
                        unreadable.insert(relative.clone());
                        continue;
                    }
                };
                let path = entry.path();
                match entry.file_type() {
                    Ok(kind) => children.push((kind, path)),
                    Err(err) => {
                        errors.push(format!("{}: {err}", path.display()));
                        unreadable.insert(relative.join(entry.file_name()));
                    }
                }
            }
            names.align(
                &dir,
                &source
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/"),
                &mut children,
            )?;
            Ok(children)
        });
        let children = match children {
            Ok(children) => children,
            Err(err) => {
                errors.push(format!("{}: {err}", dir.display()));
                unreadable.insert(relative);
                continue;
            }
        };
        for (kind, path) in children {
            let relative = path.strip_prefix(root).map_err(io::Error::other)?;
            if kind.is_dir() {
                dirs.push(relative.to_owned());
            } else if !source.as_os_str().is_empty()
                && relative.extension().is_some_and(|ext| ext == "yaml")
                && let Err(err) = visit_file(relative)
            {
                unreadable.insert(relative.to_owned());
                errors.push(format!("{}: {err}", path.display()));
            }
        }
    }
    Ok(unreadable)
}

fn take_view(
    root: &Path,
    path: &Path,
    verify: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let missing = || io::Error::other("missing view name");
    let name = path.file_name().ok_or_else(missing)?;
    let parent = Directory::open(root, path.parent().ok_or_else(missing)?)?;
    let file = parent.open_entry(name)?;
    let stage = Stage::new(root)?;
    let private = Directory::open(stage.path(), Path::new(""))?;
    parent.move_noreplace(name, &private, name, &file)?;
    let captured = stage.path().join(name);
    if let Err(error) = verify(stage.path(), Path::new(name)) {
        if let Err(restore) = private.move_noreplace(name, &parent, name, &file) {
            stage.keep();
            return Err(io::Error::other(layout::RecoveryRequired(format!(
                "{error}. Could not restore the saved view from {}. {restore}",
                captured.display()
            ))));
        }
        return Err(error);
    }
    drop(private);
    drop(file);
    stage.close()
}

fn remove_view(root: &Path, path: &Path, expected: &str) -> io::Result<()> {
    remove_checked(root, path, |dir, name| {
        if structure::content_hash(&read_regular(dir, name)?) != expected {
            return Err(io::Error::other(format!(
                "{} changed during sync",
                path.display()
            )));
        }
        Ok(())
    })
}

pub(super) fn remove_checked(
    root: &Path,
    path: &Path,
    verify: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let parents = view_parents(root, path)?;
    take_view(root, path, verify)?;
    clean_parents(root, path, parents)
}

fn view_parents(root: &Path, path: &Path) -> io::Result<Vec<layout::PublishedDirectory>> {
    let views = root.join("views");
    root.join(path)
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(&views))
        .map(layout::PublishedDirectory::capture)
        .collect()
}

fn clean_parents(
    root: &Path,
    path: &Path,
    parents: Vec<layout::PublishedDirectory>,
) -> io::Result<()> {
    let views = root.join("views");
    for parent in parents {
        let dir = parent.path();
        parent.sync()?;
        if dir == views {
            break;
        }
        match fs::remove_dir(dir) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::DirectoryNotEmpty => break,
            Err(err) => {
                return Err(io::Error::other(layout::RecoveryRequired(format!(
                    "Removed {}. Could not clean up {}. {err}",
                    path.display(),
                    dir.display()
                ))));
            }
        }
    }
    Ok(())
}

pub(super) fn conflict(path: &Path) -> io::Error {
    io::Error::other(format!(
        "Cannot reconcile reorder at {}. The external edit is preserved.",
        path.display()
    ))
}

pub(super) fn valid_view_path(path: &Path) -> bool {
    path.to_str().is_some_and(|name| {
        !name
            .split(['/', '\\'])
            .any(|s| matches!(s, "" | "." | ".." | ".git" | ARDENT_DIR))
    }) && path.components().all(|c| matches!(c, Component::Normal(_)))
        && path.starts_with("views")
        && path.components().count() >= 3
        && path.extension().is_some_and(|ext| ext == "yaml")
}

pub(super) fn at_path(path: &Path, error: io::Error) -> io::Error {
    let message = format!("{}: {error}", path.display());
    if error
        .get_ref()
        .is_some_and(|cause| cause.is::<layout::RecoveryRequired>())
    {
        return io::Error::new(error.kind(), layout::RecoveryRequired(message));
    }
    io::Error::new(error.kind(), message)
}

pub(super) fn check_revision(root: &Path, path: &Path, expected: Option<&str>) -> io::Result<()> {
    let actual = match read_regular(root, path) {
        Ok(bytes) => Some(structure::content_hash(&bytes)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(at_path(path, err)),
    };
    if actual.as_deref() != expected {
        return Err(io::Error::other(format!(
            "{} changed during sync",
            root.join(path).display()
        )));
    }
    Ok(())
}

impl Stored {
    /// Editors do not take Ardent's lock, so recheck their input before replacing it.
    pub fn save(&mut self, root: &Path, path: &Path, view: ViewFile) -> io::Result<()> {
        self.save_checked(root, path, view, MAX_SOURCE_BYTES, || Ok(()))
    }

    fn check_revision(&self, root: &Path, path: &Path) -> io::Result<()> {
        check_revision(root, path, self.digest.as_deref())
    }

    pub(super) fn save_checked(
        &mut self,
        root: &Path,
        path: &Path,
        view: ViewFile,
        limit: usize,
        before_write: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        let text = serialize(&view, limit)?;
        self.publish(root, path, view, path, &text, before_write)
    }

    /// Exercise the destination's creation and replacement access before a paired source write.
    pub(super) fn preflight_save(
        &self,
        root: &Path,
        path: &Path,
        original: Option<&[u8]>,
        candidate: &[u8],
    ) -> io::Result<()> {
        self.preflight_from(root, path, path, original, candidate)
    }

    pub(super) fn preflight_from(
        &self,
        root: &Path,
        path: &Path,
        source: &Path,
        original: Option<&[u8]>,
        candidate: &[u8],
    ) -> io::Result<()> {
        if let Some(bytes) = original {
            let target = Target::open(root, path, bytes)?;
            target.stage(candidate)?;
            return target.verify(bytes);
        }
        let parent = path
            .parent()
            .and_then(Path::to_str)
            .ok_or_else(|| io::Error::other("missing view directory"))?;
        let directory = layout::create_dir(root, parent)?;
        let stage = Stage::new(&layout::create_dir(root, "cache/tmp")?)?;
        let probe = tempfile::NamedTempFile::new_in(directory)?.into_temp_path();
        let file = Self::stage_new_file(stage.path(), root, path, source)?;
        file.persist(&probe).map_err(|e| e.error)?;
        probe.close()?;
        self.check_revision(root, path)
    }

    fn stage_new_file(
        stage: &Path,
        root: &Path,
        path: &Path,
        source: &Path,
    ) -> io::Result<tempfile::NamedTempFile> {
        let file = tempfile::NamedTempFile::new_in(stage)?;
        let reference = root.join(source);
        // A new sidecar inherits creation permissions from its destination directory.
        let new_reference;
        let reference = if source == path {
            let parent = reference
                .parent()
                .ok_or_else(|| io::Error::other("missing view directory"))?;
            let mut builder = tempfile::Builder::new();
            builder.prefix(".ardent-");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                builder.permissions(fs::Permissions::from_mode(0o666));
            }
            new_reference = builder.tempfile_in(parent)?;
            new_reference.path()
        } else {
            &reference
        };
        crate::update::prepare_access(file.path(), reference).map_err(io::Error::other)?;
        Ok(file)
    }

    pub(super) fn publish(
        &mut self,
        root: &Path,
        path: &Path,
        view: ViewFile,
        source: &Path,
        text: &str,
        before_write: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        if view.entries.is_empty() {
            before_write()?;
            self.check_revision(root, path)?;
            if let Some(expected) = &self.digest {
                remove_view(root, path, expected)?;
            }
            self.digest = None;
        } else if let Some(expected) = &self.digest {
            let bytes = read_regular(root, path)?;
            if structure::content_hash(&bytes) != *expected {
                return Err(io::Error::other(format!(
                    "{} changed during sync",
                    root.join(path).display()
                )));
            }
            Target::open(root, path, &bytes)?.replace_checked(
                &bytes,
                text.as_bytes(),
                before_write,
            )?;
            self.digest = Some(structure::content_hash(text.as_bytes()));
        } else {
            let stage = Stage::new(&layout::create_dir(root, "cache/tmp")?)?;
            layout::create_atomic_checked(
                root,
                path,
                text.as_bytes(),
                |_| Self::stage_new_file(stage.path(), root, path, source),
                || {
                    before_write()?;
                    self.check_revision(root, path)
                },
            )?;
            self.digest = Some(structure::content_hash(text.as_bytes()));
        }
        self.view = view;
        Ok(())
    }
}

/// Match repeated insert_by_id without disturbing the order of existing entries.
pub(super) fn merge_entries(view: &mut ViewFile, mut arrivals: Vec<ViewEntry>) {
    if arrivals.len() == 1
        && let Some(entry) = arrivals.pop()
    {
        view.insert_by_id(entry);
        return;
    }
    arrivals.sort_by(|a, b| a.id.cmp(&b.id));
    if view.entries.is_empty() {
        view.entries = arrivals;
        return;
    }
    let mut merged = Vec::with_capacity(view.entries.len() + arrivals.len());
    let mut incoming = arrivals.into_iter().peekable();
    for entry in view.entries.drain(..) {
        while let Some(next) = incoming.next_if(|next| next.id < entry.id) {
            merged.push(next);
        }
        merged.push(entry);
    }
    merged.extend(incoming);
    view.entries = merged;
}

pub(super) fn serialize(view: &ViewFile, limit: usize) -> io::Result<String> {
    let text = yaml::to_string(view)?;
    if text.len() > limit {
        return Err(io::Error::other(format!(
            "stored view exceeds {limit} bytes"
        )));
    }
    Ok(text)
}

mod moves;
pub(super) use moves::{Batch, pending_endpoints, recover};
#[cfg(test)]
use moves::{Move, finish, move_entries, move_whole_view};

#[cfg(test)]
mod tests;
