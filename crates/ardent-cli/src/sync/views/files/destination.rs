//! Read each destination once, then check every name again after the last expensive read.
use std::fs::File;
use std::io;
use std::path::Path;

use ardent_core::structure;
use ardent_format::MAX_SOURCE_BYTES;

use super::{at_path, changed};
use crate::sync::source;
use crate::sync::source_insertion::{self, Access, FileIdentity};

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

    fn observe(&self, root: &Path, captured: Option<(&Path, &File)>) -> io::Result<Stamp> {
        let file = source_insertion::open_project_file(root, self.path)?;
        let stamp = Stamp::read(&file)?;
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

#[derive(PartialEq, Eq)]
pub(super) struct Stamp {
    identity: FileIdentity,
    pub(super) len: u64,
    #[cfg(unix)]
    changed: (i64, i64),
    #[cfg(windows)]
    modified: std::time::SystemTime,
}

impl Stamp {
    pub(super) fn read(file: &File) -> io::Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        let metadata = file.metadata()?;
        Ok(Self {
            identity: FileIdentity::read(file)?,
            len: metadata.len(),
            #[cfg(unix)]
            changed: (metadata.ctime(), metadata.ctime_nsec()),
            #[cfg(windows)]
            modified: metadata.modified()?,
        })
    }
}

pub(super) struct Observations<'a>(Vec<(&'a Path, Stamp)>);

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
            observations.push((destination.path, stamp));
        }
        Ok(Self(observations))
    }

    pub(super) fn recheck(self, root: &Path) -> io::Result<()> {
        for (path, expected) in self.0 {
            let actual = source_insertion::open_project_file(root, path)
                .and_then(|file| Stamp::read(&file))
                .map_err(|e| at_path(path, e))?;
            if expected != actual {
                return Err(changed(path));
            }
        }
        Ok(())
    }
}
