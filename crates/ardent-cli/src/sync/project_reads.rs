use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use std::collections::{BTreeMap, btree_map::Entry};
use std::fs::{File, Metadata};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use ardent_format::{MAX_SOURCE_BYTES, patterns};

use super::{Project, settings, source, source_insertion};
use crate::{tracked, xdg};

impl Project {
    pub(crate) fn readable_files(&self, active: &dyn Fn() -> bool) -> io::Result<Vec<String>> {
        self.readable_paths(None, active)
    }

    fn readable_paths(
        &self,
        scope: Option<&str>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<String>> {
        let config = settings::load(
            &self.root,
            xdg::config_dir().as_deref(),
            settings::Read::Browse,
        )
        .map_err(|error| io::Error::other(error.to_string()))?;
        let exclude = patterns::compile(&self.root, config.exclude.as_deref().unwrap_or_default())
            .map_err(io::Error::other)?;
        Ok(tracked::project_files(&self.root, exclude, scope, active)?.paths)
    }

    fn open_readable(&self, path: &str, active: &dyn Fn() -> bool) -> io::Result<File> {
        if self
            .readable_paths(Some(path), active)?
            .binary_search_by(|name| name.as_str().cmp(path))
            .is_err()
        {
            return Err(io::Error::other(
                "file is outside the project's readable sources",
            ));
        }
        source_insertion::open_project_file(&self.root, Path::new(path))
    }

    pub(crate) fn readable_revision(
        &self,
        path: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<String> {
        let file = self.open_readable(path, active)?;
        source::content_revision(&file, active)
    }

    pub(crate) fn outline_source(
        &self,
        path: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<u8>> {
        let file = self.open_readable(path, active)?;
        let size = file.metadata()?.len();
        source::read(file, size, MAX_SOURCE_BYTES)
    }
}

struct Snapshot {
    start: u64,
    length: u64,
    revision: String,
}

/// Disk-backed immutable pages share one anonymous file for the lifetime of a planning turn.
pub(crate) struct SourceSnapshots {
    store: File,
    files: BTreeMap<String, Snapshot>,
}

impl SourceSnapshots {
    pub(crate) fn new() -> io::Result<Self> {
        Ok(Self {
            store: tempfile::tempfile()?,
            files: BTreeMap::new(),
        })
    }

    pub(crate) fn page(
        &mut self,
        project: &Project,
        path: &str,
        offset: u64,
        active: impl Fn() -> bool,
    ) -> io::Result<SourcePage> {
        // Recheck the project boundaries even for a previously captured file.
        let source = project.open_readable(path, &active)?;
        let snapshot = match self.files.entry(path.to_owned()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                if offset > source.metadata()?.len() {
                    return Err(io::Error::other(
                        "offset is beyond the end of the source file",
                    ));
                }
                let snapshot = Snapshot::capture(&mut self.store, &source, active)?;
                entry.insert(snapshot)
            }
        };
        snapshot.page(&mut self.store, offset)
    }
}

#[derive(Serialize)]
pub(crate) struct SourcePage {
    pub revision: String,
    encoding: &'static str,
    source: String,
    next_offset: Option<u64>,
}

impl Snapshot {
    fn capture(store: &mut File, file: &File, active: impl Fn() -> bool) -> io::Result<Self> {
        let start = store.seek(SeekFrom::End(0))?;
        let before = file.metadata()?;
        match Self::copy(store, file, &before, active) {
            Ok(revision) => Ok(Self {
                start,
                length: before.len(),
                revision,
            }),
            Err(error) => {
                store.set_len(start)?;
                Err(error)
            }
        }
    }

    fn copy(
        store: &mut File,
        file: &File,
        before: &Metadata,
        active: impl Fn() -> bool,
    ) -> io::Result<String> {
        let mut reader = file.take(before.len());
        let mut hash = blake3::Hasher::new();
        let mut buffer = [0; 32 * 1024];
        while reader.limit() > 0 {
            if !active() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Planning cancelled",
                ));
            }
            let n = reader.read(&mut buffer)?;
            if n == 0 {
                return Err(io::Error::other("Source changed during planning"));
            }
            hash.update(&buffer[..n]);
            store.write_all(&buffer[..n])?;
        }
        let after = file.metadata()?;
        let changed = before.len() != after.len() || before.modified()? != after.modified()?;
        #[cfg(unix)]
        let changed = {
            use std::os::unix::fs::MetadataExt;
            changed || (before.ctime(), before.ctime_nsec()) != (after.ctime(), after.ctime_nsec())
        };
        if changed {
            return Err(io::Error::other("Source changed during planning"));
        }
        Ok(hash.finalize().to_hex().to_string())
    }

    fn page(&self, store: &mut File, offset: u64) -> io::Result<SourcePage> {
        let remaining = self
            .length
            .checked_sub(offset)
            .ok_or_else(|| io::Error::other("offset is beyond the end of the source file"))?;
        let size = remaining.min(32 * 1024) as usize;
        store.seek(SeekFrom::Start(self.start + offset))?;
        let mut bytes = vec![0; size];
        store.read_exact(&mut bytes)?;
        if let Err(error) = std::str::from_utf8(&bytes)
            && error.error_len().is_none()
            && error.valid_up_to() > 0
            && (size as u64) < remaining
        {
            bytes.truncate(error.valid_up_to());
        }
        let end = offset + bytes.len() as u64;
        let (encoding, source) = match String::from_utf8(bytes) {
            Ok(text) => ("utf-8", text),
            Err(error) => ("base64", STANDARD.encode(error.as_bytes())),
        };
        Ok(SourcePage {
            source,
            encoding,
            revision: self.revision.clone(),
            next_offset: (end < self.length).then_some(end),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn discards_a_snapshot_rewritten_between_chunks() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("caller.py");
        let size = 64 * 1024;
        fs::write(&path, vec![b'a'; size])?;
        File::options()
            .write(true)
            .open(&path)?
            .set_modified(std::time::UNIX_EPOCH)?;
        let mut store = tempfile::tempfile()?;
        store.write_all(b"previous snapshot")?;
        let length = store.metadata()?.len();
        let first = std::cell::Cell::new(true);
        let result = Snapshot::capture(&mut store, &File::open(&path)?, || {
            if !first.replace(false) {
                fs::write(&path, vec![b'b'; size]).expect("rewrite the source");
            }
            true
        });
        assert_eq!(
            result.err().map(|error| error.to_string()).as_deref(),
            Some("Source changed during planning")
        );
        assert_eq!(store.metadata()?.len(), length);
        Ok(())
    }

    #[test]
    fn reads_immutable_pages_and_preserves_every_source_byte() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("caller.py");
        let text = "a".repeat(32 * 1024 - 1) + "田z";
        fs::write(&path, &text)?;
        let mut store = tempfile::tempfile()?;
        let calls = std::cell::Cell::new(0);
        assert!(
            Snapshot::capture(&mut store, &File::open(&path)?, || {
                let count = calls.get();
                calls.set(count + 1);
                count == 0
            })
            .is_err()
        );
        assert_eq!(store.metadata()?.len(), 0);
        let snap = Snapshot::capture(&mut store, &File::open(&path)?, || true)?;
        fs::write(&path, [0xe9])?;
        let first = snap.page(&mut store, 0)?;
        let second = snap.page(
            &mut store,
            first
                .next_offset
                .ok_or_else(|| io::Error::other("expected second page"))?,
        )?;
        assert_eq!(first.source + &second.source, text);
        assert_eq!(
            second.revision,
            ardent_core::structure::content_hash(text.as_bytes())
        );
        assert!(second.next_offset.is_none());
        let next = Snapshot::capture(&mut store, &File::open(&path)?, || true)?;
        let page = next.page(&mut store, 0)?;
        assert_eq!(page.encoding, "base64");
        assert_eq!(
            STANDARD.decode(page.source).map_err(io::Error::other)?,
            [0xe9]
        );
        assert!(next.page(&mut store, 2).is_err());
        assert_eq!(next.page(&mut store, 1)?.source, "");
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn capturing_a_source_excludes_concurrent_windows_writers() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let name = Path::new("source.rs");
        let path = dir.path().join(name);
        fs::write(&path, "original")?;
        let reader = source_insertion::open_project_file(dir.path(), name)?;
        assert!(File::options().write(true).open(&path).is_err());
        drop(reader);
        fs::write(path, "updated")
    }

    #[test]
    fn agent_reads_require_a_single_link() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let name = Path::new("source.py");
        let path = dir.path().join(name);
        fs::write(&path, "sample")?;
        assert!(source_insertion::open_project_file(dir.path(), name).is_ok());
        fs::hard_link(path, dir.path().join("copy.py"))?;
        assert!(source_insertion::open_project_file(dir.path(), name).is_err());
        Ok(())
    }
}
