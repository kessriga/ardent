//! Check the files that authorize a move, including absent endpoints, after the last expensive read.
use std::fs::File;
use std::io;
use std::path::Path;

use ardent_core::structure;
use ardent_format::MAX_SOURCE_BYTES;

use super::{Files, at_path, changed};
use crate::sync::source;
use crate::sync::source_insertion::{self, Access, FileStamp};

pub(in crate::sync::views) struct Destination<'a> {
    path: &'a Path,
    expected: Expected<'a>,
}

enum Expected<'a> {
    Digest(String),
    Contents(&'a str, Option<&'a str>),
    Copy(&'a str),
}

impl<'a> Destination<'a> {
    pub(super) fn revision(path: &'a Path, digest: String) -> Self {
        Self {
            path,
            expected: Expected::Digest(digest),
        }
    }

    pub(in crate::sync::views) fn contents(
        path: &'a Path,
        text: &'a str,
        merged: Option<&'a str>,
    ) -> Self {
        Self {
            path,
            expected: Expected::Contents(text, merged),
        }
    }

    pub(in crate::sync::views) fn copy(path: &'a Path, text: &'a str) -> Self {
        Self {
            path,
            expected: Expected::Copy(text),
        }
    }

    fn observe(&self, root: &Path, captured: Option<(&Path, &File)>) -> io::Result<FileStamp> {
        let file = source_insertion::open_project_file(root, self.path)?;
        let stamp = FileStamp::read(&file)?;
        let bytes = source::read(&file, stamp.len, MAX_SOURCE_BYTES)?;
        let matches = match &self.expected {
            Expected::Digest(hash) => structure::content_hash(&bytes) == *hash,
            Expected::Contents(text, merged) => {
                bytes == text.as_bytes() || merged.is_some_and(|text| bytes == text.as_bytes())
            }
            Expected::Copy(text) => {
                let (path, original) = captured.ok_or_else(|| changed(self.path))?;
                if Access::read(path, original)? != Access::read(&root.join(self.path), &file)? {
                    return Err(io::Error::other(
                        "File metadata differs. Both views are preserved.",
                    ));
                }
                bytes == text.as_bytes()
            }
        };
        if !matches {
            return Err(io::Error::other("destination changed during sync"));
        }
        Ok(stamp)
    }
}

#[cfg(test)]
type ReadHook = Box<dyn FnOnce(&Path) -> io::Result<()>>;

#[cfg(test)]
thread_local! {
    static AFTER_READ: std::cell::Cell<Option<ReadHook>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(super) fn after_read(hook: impl FnOnce(&Path) -> io::Result<()> + 'static) {
    AFTER_READ.set(Some(Box::new(hook)));
}

pub(super) struct Observation<'a> {
    path: &'a Path,
    stamp: Option<FileStamp>,
}

fn open(root: &Path, path: &Path) -> io::Result<Option<File>> {
    match source_insertion::open_project_file(root, path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(at_path(path, error)),
    }
}

impl<'a> Observation<'a> {
    pub(super) fn read(root: &Path, path: &'a Path) -> io::Result<(Self, Option<Vec<u8>>)> {
        let Some(file) = open(root, path)? else {
            return Ok((Self { path, stamp: None }, None));
        };
        let stamp = FileStamp::read(&file)?;
        let bytes = source::read(file, stamp.len, MAX_SOURCE_BYTES)?;
        Ok((
            Self {
                path,
                stamp: Some(stamp),
            },
            Some(bytes),
        ))
    }

    pub(super) fn published(root: &Path, path: &'a Path, files: &Files) -> io::Result<Self> {
        let expected = files
            .get(path)
            .ok_or_else(|| changed(path))?
            .digest
            .as_deref();
        let (observation, bytes) = Self::read(root, path)?;
        if bytes.as_deref().map(structure::content_hash).as_deref() != expected {
            return Err(changed(path));
        }
        Ok(observation)
    }

    pub(super) fn recheck(&self, root: &Path) -> io::Result<()> {
        let actual = open(root, self.path)?
            .as_ref()
            .map(FileStamp::read)
            .transpose()?;
        if actual != self.stamp {
            return Err(changed(self.path));
        }
        Ok(())
    }
}

pub(super) struct Observations<'a>(Vec<Observation<'a>>);

impl<'a> Observations<'a> {
    pub(super) fn read(
        root: &Path,
        destinations: &[Destination<'a>],
        captured: Option<(&Path, &File)>,
    ) -> io::Result<Self> {
        let mut observations = Vec::with_capacity(destinations.len());
        for destination in destinations {
            let stamp = destination
                .observe(root, captured)
                .map_err(|e| at_path(destination.path, e))?;
            observations.push(Observation {
                path: destination.path,
                stamp: Some(stamp),
            });
        }
        #[cfg(test)]
        if (captured.is_some() || !destinations.is_empty())
            && let Some(hook) = AFTER_READ.take()
        {
            hook(root)?;
        }
        Ok(Self(observations))
    }

    pub(super) fn recheck(self, root: &Path) -> io::Result<()> {
        for observation in self.0 {
            observation.recheck(root)?;
        }
        Ok(())
    }
}
