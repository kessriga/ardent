//! One view can be in private storage at a time under the project lock.
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};

use ardent_core::layout::{self, RecoveryRequired, WORKSPACE_MOVES_DIR};
use ardent_core::{structure, yaml};
use ardent_format::MAX_SOURCE_BYTES;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::destination::{Destination, Observations, Stamp};
use super::{Directory, Stage, changed, read_regular, valid_view_path};
use crate::sync::source;
use crate::sync::source_insertion::FileIdentity;

const RECORD: &str = "view-removal.yaml";
const ORIGINAL: &str = "original";
const VERIFIED: &str = "verified";
// Older records may still have a saved edit from an open Unix file.
const LATE: &str = "late-edit";

#[cfg(test)]
type RemovalHook = Box<dyn FnOnce(&Path) -> io::Result<()>>;

#[cfg(test)]
thread_local! {
    static AFTER_MARKER: std::cell::Cell<Option<RemovalHook>> = const { std::cell::Cell::new(None) };
    static AFTER_READ: std::cell::Cell<Option<RemovalHook>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(in crate::sync::views) fn after_marker(hook: impl FnOnce(&Path) -> io::Result<()> + 'static) {
    AFTER_MARKER.set(Some(Box::new(hook)));
}

#[cfg(test)]
pub(in crate::sync::views) fn after_read(hook: impl FnOnce(&Path) -> io::Result<()> + 'static) {
    AFTER_READ.set(Some(Box::new(hook)));
}

fn record() -> PathBuf {
    Path::new(WORKSPACE_MOVES_DIR).join(RECORD)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    schema: u32,
    checksum: String,
    removal: Removal,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Removal {
    source: PathBuf,
    parent: FileIdentity,
    original: FileIdentity,
    stage: PathBuf,
    private: FileIdentity,
}

fn invalid() -> io::Error {
    io::Error::other("Invalid or replaced view removal record, directory or file")
}

fn parts(source: &Path) -> io::Result<(&Path, &OsStr)> {
    if !valid_view_path(source) {
        return Err(invalid());
    }
    Ok((
        source.parent().ok_or_else(invalid)?,
        source.file_name().ok_or_else(invalid)?,
    ))
}

impl Record {
    fn new(removal: Removal) -> io::Result<Self> {
        Ok(Self {
            schema: 1,
            checksum: structure::content_hash(&serde_json::to_vec(&removal)?),
            removal,
        })
    }

    fn check(&self, root: &Path) -> io::Result<()> {
        if self.checksum != structure::content_hash(&serde_json::to_vec(&self.removal)?)
            || read_regular(root, &record())? != yaml::to_string(self)?.as_bytes()
        {
            return Err(invalid());
        }
        Ok(())
    }

    fn prepare(root: &Path, path: &Path, parent: &Directory, file: &File) -> io::Result<Self> {
        let storage = layout::create_dir(root, WORKSPACE_MOVES_DIR)?;
        let stage = Stage::new(&storage)?;
        let private = Directory::open(stage.path(), Path::new(""))?;
        parent.require_same_mount(&private)?;
        let removal = Self::new(Removal {
            source: path.to_owned(),
            parent: parent.file_id()?,
            original: FileIdentity::read(file)?,
            stage: stage
                .path()
                .strip_prefix(root)
                .map_err(io::Error::other)?
                .to_owned(),
            private: private.file_id()?,
        })?;
        layout::sync_dir(stage.path())?;
        #[cfg(windows)]
        layout::sync_dir(stage.outer_path())?;
        layout::sync_dir(&storage)?;
        let text = yaml::to_string(&removal)?;
        let result = layout::create_atomic_checked(
            root,
            &record(),
            text.as_bytes(),
            |dir| NamedTempFile::new_in(dir),
            || Ok(()),
        );
        if result.is_ok()
            || result
                .as_ref()
                .is_err_and(|e| e.get_ref().is_some_and(|e| e.is::<layout::DirectorySync>()))
        {
            stage.keep();
        }
        result?;
        Ok(removal)
    }

    fn execute(
        self,
        root: &Path,
        file: File,
        expected: &str,
        destinations: &[Destination<'_>],
    ) -> io::Result<()> {
        self.check(root)?;
        if let Err(error) = self.removal.capture(root, &file) {
            // Cancel only an unused capture. A failed move can still have reached disk.
            let (_, private) = self.removal.pin(root)?;
            if fs::read_dir(private.pinned_path()?)?.next().is_some() {
                return Err(self.removal.retained(root, error));
            }
            drop(private);
            self.clear(root)?;
            return Err(error);
        }
        let result = self.retire(root, &file, expected, destinations);
        drop(file);
        self.settle(root)
            .map_err(|e| self.removal.retained(root, e))?;
        result
    }

    fn retire(
        &self,
        root: &Path,
        file: &File,
        expected: &str,
        destinations: &[Destination<'_>],
    ) -> io::Result<()> {
        let before = self.verify_capture(root, file, expected)?;
        self.check(root)?;
        #[cfg(test)]
        if let Some(hook) = AFTER_MARKER.take() {
            hook(root)?;
        }

        // Keep the original named until the last receiver and open-writer checks have passed.
        let (parent, private) = self.removal.pin(root)?;
        let original = private.pinned_path()?.join(ORIGINAL);
        let observed = Observations::read(root, destinations, Some((&original, file)))?;
        #[cfg(test)]
        if let Some(hook) = AFTER_READ.take() {
            hook(root)?;
        }
        observed.recheck(root)?;
        let (_, name) = parts(&self.removal.source)?;
        match parent.open_entry(name) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
            Ok(_) => return Err(changed(&self.removal.source)),
        }
        self.removal
            .require_original(&private.open_entry(OsStr::new(ORIGINAL))?)?;
        if before != Stamp::read(file)? {
            return Err(changed(&self.removal.source));
        }
        fs::remove_file(original)
    }

    fn verify_capture(&self, root: &Path, file: &File, expected: &str) -> io::Result<Stamp> {
        let (parent, private) = self.removal.pin(root)?;
        let dir = private.pinned_path()?;
        layout::sync_dir(&dir)?;
        layout::sync_dir(&parent.pinned_path()?)?;
        self.removal
            .require_original(&private.open_entry(OsStr::new(ORIGINAL))?)?;
        let before = Stamp::read(file)?;
        let bytes = source::read(file, before.len, MAX_SOURCE_BYTES)?;
        if structure::content_hash(&bytes) != expected {
            return Err(changed(&self.removal.source));
        }
        drop(bytes);
        File::create_new(dir.join(VERIFIED))?.sync_all()?;
        layout::sync_dir(&dir)?;
        Ok(before)
    }

    fn settle(&self, root: &Path) -> io::Result<()> {
        self.check(root)?;
        self.removal.restore(root)?;
        self.clear(root)
    }

    fn clear(&self, root: &Path) -> io::Result<()> {
        self.check(root)?;
        let storage = Directory::open(root, Path::new(WORKSPACE_MOVES_DIR))?;
        fs::remove_file(storage.pinned_path()?.join(RECORD))?;
        layout::sync_dir(&storage.pinned_path()?)?;
        self.removal.cleanup(root);
        Ok(())
    }
}

impl Removal {
    fn pin(&self, root: &Path) -> io::Result<(Directory, Directory)> {
        let (parent, _) = parts(&self.source)?;
        let mut path = self
            .stage
            .strip_prefix(WORKSPACE_MOVES_DIR)
            .map_err(|_| invalid())?
            .components();
        if !matches!(path.next(), Some(Component::Normal(name)) if name.to_str().is_some_and(|s| s.starts_with(".ardent-")))
        {
            return Err(invalid());
        }
        #[cfg(windows)]
        if path.next() != Some(Component::Normal(OsStr::new("private"))) {
            return Err(invalid());
        }
        if path.next().is_some() {
            return Err(invalid());
        }
        let parent = Directory::open(root, parent)?;
        let private = Directory::open(root, &self.stage)?;
        if parent.file_id()? != self.parent || private.file_id()? != self.private {
            return Err(invalid());
        }
        Ok((parent, private))
    }

    fn require_original(&self, file: &File) -> io::Result<()> {
        if !file.metadata()?.is_file() || FileIdentity::read(file)? != self.original {
            return Err(invalid());
        }
        Ok(())
    }

    fn capture(&self, root: &Path, file: &File) -> io::Result<()> {
        let (parent, private) = self.pin(root)?;
        let (_, name) = parts(&self.source)?;
        self.require_original(&parent.open_entry(name)?)?;
        parent.move_noreplace(name, &private, OsStr::new(ORIGINAL), file)
    }

    fn restore(&self, root: &Path) -> io::Result<()> {
        let (parent, private) = self.pin(root)?;
        let dir = private.pinned_path()?;
        let (_, name) = parts(&self.source)?;
        let verified = dir.join(VERIFIED).try_exists()?;
        match private.open_entry(OsStr::new(ORIGINAL)) {
            Ok(saved) => {
                self.require_original(&saved)?;
                private.move_noreplace(OsStr::new(ORIGINAL), &parent, name, &saved)?;
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                if !verified {
                    // An editor can replace the source before capture. Leave it to the outer plan's revision check.
                    if fs::read_dir(&dir)?.next().is_some()
                        || !parent.open_entry(name)?.metadata()?.is_file()
                    {
                        return Err(invalid());
                    }
                } else if dir.join(LATE).try_exists()? {
                    let saved = private.open_entry(OsStr::new(LATE))?;
                    if !saved.metadata()?.is_file() {
                        return Err(invalid());
                    }
                    private.move_noreplace(OsStr::new(LATE), &parent, name, &saved)?;
                }
            }
            Err(err) => return Err(err),
        }
        layout::sync_dir(&parent.pinned_path()?)?;
        layout::sync_dir(&dir)
    }

    fn cleanup(&self, root: &Path) {
        if let Ok((_, private)) = self.pin(root)
            && let Ok(dir) = private.pinned_path()
        {
            let _ = fs::remove_file(dir.join(VERIFIED));
        }
        Directory::remove_empty_stage(root, &self.stage, self.private);
    }

    fn retained(&self, root: &Path, err: io::Error) -> io::Error {
        io::Error::other(RecoveryRequired(format!(
            "Cannot finish removing {}. Inspect {} and run ardent sync. {err}",
            self.source.display(),
            root.join(&self.stage).display()
        )))
    }
}

pub(super) fn take(
    root: &Path,
    path: &Path,
    expected: &str,
    destinations: &[Destination<'_>],
) -> io::Result<()> {
    let (parent, name) = parts(path)?;
    let parent = Directory::open(root, parent)?;
    let file = parent.open_entry(name)?;
    let record = Record::prepare(root, path, &parent, &file)?;
    record.execute(root, file, expected, destinations)
}

pub(in crate::sync) fn require_settled(root: &Path) -> io::Result<()> {
    if root.join(record()).try_exists()? {
        return Err(io::Error::other(
            "An interrupted view removal needs recovery. Run ardent sync.",
        ));
    }
    Ok(())
}

pub(in crate::sync) fn recover(root: &Path) -> io::Result<()> {
    let bytes = match read_regular(root, &record()) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
    let record: Record = yaml::read(text, 1).map_err(io::Error::other)?;
    record
        .settle(root)
        .map_err(|e| record.removal.retained(root, e))
}

#[cfg(test)]
mod tests;
