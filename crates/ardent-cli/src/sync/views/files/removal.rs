//! One view can be in private storage at a time under the project lock.
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};

use ardent_core::layout::{self, RecoveryRequired, WORKSPACE_MOVES_DIR};
use ardent_core::{structure, yaml};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::{Directory, Stage, read_regular, valid_view_path};
use crate::sync::source_insertion::FileIdentity;

const RECORD: &str = "view-removal.yaml";
const ORIGINAL: &str = "original";
const VERIFIED: &str = "verified";
const LATE: &str = "late-edit";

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

    fn settle(&self, root: &Path) -> io::Result<()> {
        self.check(root)?;
        self.removal.restore(root)?;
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

    fn capture(&self, root: &Path, file: &File) -> io::Result<Directory> {
        let (parent, private) = self.pin(root)?;
        let (_, name) = parts(&self.source)?;
        self.require_original(&parent.open_entry(name)?)?;
        parent.move_noreplace(name, &private, OsStr::new(ORIGINAL), file)?;
        layout::sync_dir(&private.pinned_path()?)?;
        layout::sync_dir(&parent.pinned_path()?)?;
        self.require_original(&private.open_entry(OsStr::new(ORIGINAL))?)?;
        Ok(private)
    }

    fn retire(
        &self,
        private: &Directory,
        file: &File,
        expected: &str,
        before: &fs::Metadata,
    ) -> io::Result<()> {
        let dir = private.pinned_path()?;
        // Both names may be absent only after the captured file passed verification.
        File::create_new(dir.join(VERIFIED))?.sync_all()?;
        layout::sync_dir(&dir)?;
        self.require_original(&private.open_entry(OsStr::new(ORIGINAL))?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let now = file.metadata()?;
            if (before.ctime(), before.ctime_nsec()) != (now.ctime(), now.ctime_nsec()) {
                return Err(io::Error::other("view changed during removal"));
            }
        }
        fs::remove_file(dir.join(ORIGINAL))?;
        #[cfg(unix)]
        save_late_edit(&dir, file, expected)?;
        #[cfg(windows)]
        let _ = (file, expected, before);
        Ok(())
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
                    self.require_original(&parent.open_entry(name)?)?;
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

// A Unix writer can still save through the original descriptor during verification.
#[cfg(unix)]
fn save_late_edit(dir: &Path, mut file: &File, expected: &str) -> io::Result<()> {
    use std::io::Seek;
    let mut hash = blake3::Hasher::new();
    hash.update_reader(&mut file)?;
    if hash.finalize().to_hex().as_str() == expected {
        return Ok(());
    }
    file.rewind()?;
    let mut saved = NamedTempFile::new_in(dir)?;
    io::copy(&mut file, &mut saved)?;
    saved.as_file().sync_all()?;
    saved
        .persist_noclobber(dir.join(LATE))
        .map_err(|e| e.error)?;
    layout::sync_dir(dir)?;
    Err(io::Error::other("view changed during removal"))
}

pub(super) fn take(
    root: &Path,
    path: &Path,
    expected: &str,
    verify: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let (parent, name) = parts(path)?;
    let parent = Directory::open(root, parent)?;
    let file = parent.open_entry(name)?;
    let record = Record::prepare(root, path, &parent, &file)?;
    record.check(root)?;
    let result = record.removal.capture(root, &file).and_then(|private| {
        let before = file.metadata()?;
        verify(&private.pinned_path()?, Path::new(ORIGINAL))?;
        record.check(root)?;
        record.removal.retire(&private, &file, expected, &before)
    });
    drop(file);
    record
        .settle(root)
        .map_err(|e| record.removal.retained(root, e))?;
    result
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
