//! Validate one source insertion and publish it while the caller owns the project lock.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Seek, Write};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use ardent_core::layout::{self, DirectorySync, PublishedDirectory};
use ardent_core::outline::{self, Node, Outline};
use ardent_format::{FormatPlugin, MAX_SOURCE_BYTES};
use same_file::Handle;
use serde::{Deserialize, Serialize};

mod replacement;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "android"))]
mod unix_metadata;
#[cfg(windows)]
mod windows_metadata;

use super::source;
use crate::{staging::Stage, update};
pub(super) use ardent_core::layout::RecoveryRequired;
pub(super) use replacement::{Access, Replacement};

pub(super) struct Insertion {
    pub bytes: Vec<u8>,
    pub path: String,
    pub remapped: BTreeMap<String, String>,
    pub outline: Outline,
}

pub(super) fn prepare(
    file: &str,
    original: &[u8],
    before: &Outline,
    parent_index: usize,
    child_type: &str,
    (offset, inserted): (usize, Vec<u8>),
    plugin: &mut FormatPlugin,
) -> io::Result<Insertion> {
    let parent = &before.nodes[parent_index];
    let bytes = insert(original, parent, offset, &inserted)?;
    let after = plugin.outline(file, &bytes).map_err(io::Error::other)?;
    let span = offset..offset + inserted.len();
    let child = inserted_child(&after, parent, child_type, span.clone())?;
    let moved = survivors(before, &after, child, &span, &bytes)?;
    Ok(Insertion {
        bytes,
        path: child.path.clone(),
        remapped: moved,
        outline: after,
    })
}

fn survivors(
    before: &Outline,
    after: &Outline,
    child: &Node,
    span: &Range<usize>,
    candidate: &[u8],
) -> io::Result<BTreeMap<String, String>> {
    let ancestors: BTreeSet<_> = std::iter::successors(outline::parent_path(&child.path), |p| {
        outline::parent_path(p)
    })
    .collect();
    let prefix = format!("{}/", child.path);
    let mut remaining = after
        .nodes
        .iter()
        .filter(|n| n.path != child.path && !n.path.starts_with(&prefix));
    let bad = || io::Error::other("the insertion changed another outline node");
    let unshift = |offset: usize| offset - offset.saturating_sub(span.start).min(span.len());
    let mut paths = HashMap::new();
    let mut moved = BTreeMap::new();
    for old in &before.nodes {
        let new = remaining.next().ok_or_else(bad)?;
        let parent = match outline::parent_path(&old.path) {
            Some(parent) => Some(*paths.get(parent).ok_or_else(bad)?),
            None => None,
        };
        if outline::parent_path(&new.path) != parent
            || old.name() != new.name()
            || old.kind != new.kind
            || old.type_tag != new.type_tag
            || old.range.start != unshift(new.range.start)
            || old.range.end != unshift(new.range.end)
        {
            return Err(bad());
        }
        // A neighboring Markdown block can acquire spacing before the inserted block.
        // Its source must not acquire any of the new declaration or item text.
        let overlap = span.start.max(new.range.start)..span.end.min(new.range.end);
        if !overlap.is_empty()
            && !ancestors.contains(new.path.as_str())
            && !shared_block_spacing(candidate, overlap, new, child)
        {
            return Err(bad());
        }
        paths.insert(old.path.as_str(), new.path.as_str());
        if old.path != new.path {
            moved.insert(old.path.clone(), new.path.clone());
        }
    }
    if remaining.next().is_some() {
        return Err(bad());
    }
    Ok(moved)
}

/// The scanner can include the next quoted line's continuation prefix in the preceding Markdown item.
fn shared_block_spacing(
    source: &[u8],
    span: Range<usize>,
    previous: &Node,
    inserted: &Node,
) -> bool {
    let Some(bytes) = source.get(span.clone()) else {
        return false;
    };
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return true;
    }
    if !previous.type_tag.starts_with("markdown.") || span.end > inserted.range.start {
        return false;
    }
    let prefix = |start: usize| {
        source
            .get(..start)
            .and_then(|s| s.rsplit(|b| *b == b'\n').next())
    };
    let Some(continuation) = prefix(inserted.range.start) else {
        return false;
    };
    if !continuation.contains(&b'>')
        || !continuation
            .iter()
            .all(|b| matches!(b, b'>' | b' ' | b'\t'))
        || prefix(previous.range.start) != Some(continuation)
    {
        return false;
    }
    let line_start = inserted.range.start - continuation.len();
    span.start >= line_start
        || source[span.start..span.end.min(line_start)]
            .iter()
            .all(u8::is_ascii_whitespace)
}

fn insert(original: &[u8], parent: &Node, offset: usize, bytes: &[u8]) -> io::Result<Vec<u8>> {
    let range = parent
        .source_range()
        .ok_or_else(|| io::Error::other("the parent has no source"))?;
    if bytes.is_empty()
        || range.end > original.len()
        || !(range.start..=range.end).contains(&offset)
    {
        return Err(io::Error::other(
            "invalid insertion into the selected parent",
        ));
    }
    let size = original
        .len()
        .checked_add(bytes.len())
        .filter(|n| *n <= MAX_SOURCE_BYTES)
        .ok_or_else(|| io::Error::other("inserted source exceeds the format size limit"))?;
    let mut result = Vec::with_capacity(size);
    result.extend_from_slice(&original[..offset]);
    result.extend_from_slice(bytes);
    result.extend_from_slice(&original[offset..]);
    Ok(result)
}

fn inserted_child<'a>(
    outline: &'a Outline,
    parent: &Node,
    child_type: &str,
    inserted: Range<usize>,
) -> io::Result<&'a Node> {
    let unshift =
        |offset: usize| offset - offset.saturating_sub(inserted.start).min(inserted.len());
    if !outline.nodes.iter().any(|n| {
        n.path == parent.path
            && n.type_tag == parent.type_tag
            && unshift(n.range.start) == parent.range.start
            && unshift(n.range.end) == parent.range.end
    }) {
        return Err(io::Error::other(
            "the insertion changed the selected parent",
        ));
    }
    let mut children = outline.nodes.iter().filter(|n| {
        outline::parent_path(&n.path) == Some(parent.path.as_str())
            && n.range.start >= inserted.start
            && n.range.end <= inserted.end
            && !n.range.is_empty()
    });
    let child = children.next().filter(|n| n.type_tag == child_type);
    match (child, children.next()) {
        (Some(child), None) => Ok(child),
        _ => Err(io::Error::other(
            "the insertion must create one direct child of the requested type",
        )),
    }
}

pub(super) struct Target<'a> {
    root: &'a Path,
    relative_dir: &'a Path,
    name: &'a OsStr,
    directory: Directory,
    revision: Revision,
}

impl<'a> Target<'a> {
    pub(super) fn open(root: &'a Path, relative: &'a Path, original: &[u8]) -> io::Result<Self> {
        if !relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(io::Error::other("invalid tracked source path"));
        }
        let name = relative
            .file_name()
            .ok_or_else(|| io::Error::other("missing source file name"))?;
        let relative_dir = relative
            .parent()
            .ok_or_else(|| io::Error::other("missing source directory"))?;
        let directory = Directory::open(root, relative_dir)?;
        let revision = directory.revision(name, original, None)?;
        Ok(Self {
            root,
            relative_dir,
            name,
            directory,
            revision,
        })
    }

    pub(super) fn same_access(&self, other: &Target<'_>) -> io::Result<bool> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let access = |target: &Target<'_>| -> io::Result<_> {
                let file = target.revision.identity.as_file();
                let metadata = file.metadata()?;
                Ok((
                    metadata.mode(),
                    metadata.uid(),
                    metadata.gid(),
                    #[cfg(target_os = "macos")]
                    exacl::getfacl(unix_metadata::inode_path(&metadata), None)?,
                    #[cfg(any(target_os = "linux", target_os = "android"))]
                    unix_metadata::access_acl(file)?,
                ))
            };
            Ok(access(self)? == access(other)?)
        }
        #[cfg(windows)]
        {
            Ok(self.revision.metadata.same_access(&other.revision.metadata))
        }
    }

    pub(super) fn verify(&self, original: &[u8]) -> io::Result<()> {
        self.verify_against(original, None)
    }

    fn verify_against(&self, original: &[u8], locked: Option<&File>) -> io::Result<()> {
        let directory = Directory::open(self.root, self.relative_dir)?;
        if self.directory.identity()? != directory.identity()?
            || self.revision != directory.revision(self.name, original, locked)?
        {
            return Err(stale());
        }
        Ok(())
    }

    fn recheck_source(&self) -> io::Result<()> {
        let directory = Directory::open(self.root, self.relative_dir)?;
        if self.directory.identity()? != directory.identity()?
            || self.revision.stamp != FileStamp::read(&directory.open_entry(self.name)?)?
        {
            return Err(stale());
        }
        Ok(())
    }

    pub(super) fn identity(&self) -> io::Result<FileIdentity> {
        FileIdentity::read(self.revision.identity.as_file())
    }

    pub(super) fn replace(&self, original: &[u8], candidate: &[u8]) -> io::Result<()> {
        self.replace_checked(original, candidate, || Ok(()))
    }

    pub(super) fn replace_checked(
        &self,
        original: &[u8],
        candidate: &[u8],
        before_write: impl Fn() -> io::Result<()>,
    ) -> io::Result<()> {
        let staged = self.stage(candidate)?;
        let parent = self.publication_directory()?;
        staged.publish_project(self, original, || Ok(()), &before_write)?;
        self.sync_published_parent(parent).map_err(Into::into)
    }

    pub(super) fn publication_directory(&self) -> io::Result<PublishedDirectory> {
        PublishedDirectory::from_metadata(
            &self.root.join(self.relative_dir),
            &self.directory.identity()?.as_file().metadata()?,
        )
    }

    pub(super) fn sync_published_parent(
        &self,
        directory: PublishedDirectory,
    ) -> Result<(), DirectorySync> {
        self.sync_parent()
            .map_err(|source| DirectorySync { directory, source })
    }

    pub(super) fn sync_parent(&self) -> io::Result<()> {
        layout::sync_dir(&self.directory.pinned_path()?)
    }

    pub(super) fn stage(&self, candidate: &[u8]) -> io::Result<Replacement> {
        self.prepare_stage(candidate, &self.directory.pinned_path()?)
    }

    pub(super) fn stage_in(
        &self,
        candidate: &[u8],
        staging_parent: &Path,
    ) -> io::Result<Replacement> {
        let replacement = self.prepare_stage(candidate, staging_parent)?;
        let same_volume = replacement.identity.volume == self.identity()?.volume;
        #[cfg(target_os = "linux")]
        let same_volume = same_volume
            && mount_id(&replacement.staging_dir.file)? == mount_id(&self.directory.file)?;
        if !same_volume {
            return Err(io::Error::other(
                "workspace source and staging directory must share a filesystem mount",
            ));
        }
        Ok(replacement)
    }

    fn prepare_stage(&self, candidate: &[u8], staging_parent: &Path) -> io::Result<Replacement> {
        let path = self.directory.pinned_path()?;
        let current_dir = Directory::open(self.root, self.relative_dir)?;
        if self.directory.identity()? != current_dir.identity()? {
            return Err(stale());
        }
        let stage = Stage::new(staging_parent)?;
        let staging_dir = Directory::open(stage.path(), Path::new(""))?;
        let staged_path = staging_dir.pinned_path()?.join("candidate");
        let reference = path.join(self.name);
        #[cfg(windows)]
        let _pin = windows_metadata::pin_source(&reference, &self.revision.identity)?;
        let mut staged = staging_dir.create_candidate(&staged_path, &reference)?;
        staged.write_all(candidate)?;
        update::prepare_access(&staged_path, &reference).map_err(io::Error::other)?;
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "android"))]
        unix_metadata::preserve(self.revision.identity.as_file(), &staged)?;
        #[cfg(windows)]
        self.revision.metadata.verify_copy(&staged_path, &staged)?;
        staged.sync_all()?;
        let identity = FileIdentity::read(&staged)?;
        Ok(Replacement {
            identity,
            staging_dir,
            digest: blake3::hash(candidate),
            access: replacement::Access::read(&staged_path, &staged)?,
            stage,
        })
    }
}

#[cfg(target_os = "linux")]
fn mount_id(file: &File) -> io::Result<u64> {
    use rustix::fs::{self as posix, AtFlags, StatxFlags};
    let stat = posix::statx(file, "", AtFlags::EMPTY_PATH, StatxFlags::MNT_ID)?;
    if stat.stx_mask & StatxFlags::MNT_ID.bits() == 0 {
        return Err(io::Error::other(
            "cannot verify the workspace staging mount",
        ));
    }
    Ok(stat.stx_mnt_id)
}

/// Identifies the file object across an atomic rename and process restart.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FileIdentity {
    volume: u64,
    index: u64,
}

impl FileIdentity {
    pub(super) fn revision(self, digest: &str) -> String {
        format!("{digest}:{}:{}", self.volume, self.index)
    }

    pub(super) fn read(file: &File) -> io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let metadata = file.metadata()?;
            Ok(Self {
                volume: metadata.dev(),
                index: metadata.ino(),
            })
        }
        #[cfg(windows)]
        {
            let info = winapi_util::file::information(file)?;
            Ok(Self {
                volume: info.volume_serial_number(),
                index: info.file_index(),
            })
        }
    }
}

fn stale() -> io::Error {
    io::Error::other("the selected source changed; refresh the outline and retry")
}

#[derive(PartialEq, Eq)]
pub(super) struct FileStamp {
    identity: FileIdentity,
    pub(super) len: u64,
    // Unix ctime covers permission and ownership changes as well as file contents.
    #[cfg(unix)]
    changed: (i64, i64),
    #[cfg(windows)]
    modified: std::time::SystemTime,
}

impl FileStamp {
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

#[derive(PartialEq, Eq)]
struct Revision {
    identity: Handle,
    stamp: FileStamp,
    #[cfg(windows)]
    metadata: windows_metadata::MetadataStamp,
}

pub(in crate::sync) struct Directory {
    #[cfg(unix)]
    file: File,
    #[cfg(windows)]
    path: PathBuf,
    #[cfg(windows)]
    pins: Vec<File>,
}

/// Keep every ancestor pinned while opening an agent read under the project root.
pub(super) fn open_project_file(root: &Path, relative: &Path) -> io::Result<File> {
    if !relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(io::Error::other("expected a project-relative source path"));
    }
    let name = relative
        .file_name()
        .ok_or_else(|| io::Error::other("missing source file name"))?;
    let directory = Directory::open(root, relative.parent().ok_or_else(stale)?)?;
    let file = directory.open_entry(name)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other(
            "expected a regular source file with one link",
        ));
    }
    Ok(file)
}

impl Directory {
    pub(in crate::sync) fn remove_empty_stage(
        root: &Path,
        directory: &Path,
        identity: FileIdentity,
    ) {
        let (Some(parent), Some(name)) = (directory.parent(), directory.file_name()) else {
            return;
        };
        let Ok(container) = Directory::open(root, parent) else {
            return;
        };
        let Ok(path) = container.pinned_path() else {
            return;
        };
        if container
            .open_entry(name)
            .and_then(|f| FileIdentity::read(&f))
            .ok()
            != Some(identity)
        {
            return;
        }
        // Never follow a substituted ancestor or recursively remove an unexpected entry.
        let _removed = std::fs::remove_dir(path.join(name));
        #[cfg(windows)]
        if _removed.is_ok() {
            let outer_id = container.file_id();
            drop(container);
            if let (Ok(id), Some(name), Ok(base)) = (
                outer_id,
                parent.file_name(),
                Directory::open(root, parent.parent().unwrap_or(parent)),
            ) && base
                .open_entry(name)
                .and_then(|f| FileIdentity::read(&f))
                .ok()
                == Some(id)
                && let Ok(base) = base.pinned_path()
            {
                let _ = std::fs::remove_dir(base.join(name));
            }
        }
    }

    /// Pin a regular single-link file or a directory without following a symlink.
    pub(in crate::sync) fn open_entry(&self, name: &OsStr) -> io::Result<File> {
        #[cfg(unix)]
        let file = {
            use rustix::fs::{self as posix, Mode, OFlags};
            File::from(posix::openat(
                &self.file,
                name,
                OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
                Mode::empty(),
            )?)
        };
        #[cfg(windows)]
        let file = {
            use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
            // Windows can defer the last-write timestamp until a writer closes its handle.
            const FILE_SHARE_READ_DELETE: u32 = 0x5;
            let file = File::options()
                .read(true)
                .share_mode(FILE_SHARE_READ_DELETE)
                .custom_flags(0x00200000 | 0x02000000)
                .open(self.path.join(name))?;
            if file.metadata()?.file_attributes() & 0x400 != 0 {
                return Err(io::Error::other("source is a reparse point"));
            }
            file
        };
        let metadata = file.metadata()?;
        #[cfg(unix)]
        let links = std::os::unix::fs::MetadataExt::nlink(&metadata);
        #[cfg(windows)]
        let links = winapi_util::file::information(&file)?.number_of_links();
        if !metadata.is_dir() && (!metadata.is_file() || links != 1) {
            return Err(io::Error::other(
                "expected a regular source file with one link",
            ));
        }
        Ok(file)
    }

    pub(in crate::sync) fn require_same_mount(&self, other: &Self) -> io::Result<()> {
        if self.file_id()?.volume != other.file_id()?.volume {
            return Err(io::Error::other(
                "workspace move and staging directory must share a volume",
            ));
        }
        #[cfg(target_os = "linux")]
        if mount_id(&self.file)? != mount_id(&other.file)? {
            return Err(io::Error::other(
                "workspace move and staging directory must share a filesystem mount",
            ));
        }
        Ok(())
    }

    pub(in crate::sync) fn move_noreplace(
        &self,
        from: &OsStr,
        dest: &Directory,
        to: &OsStr,
        _entry: &File,
    ) -> io::Result<()> {
        #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
        {
            use rustix::fs::{self as posix, RenameFlags};
            Ok(posix::renameat_with(
                &self.file,
                from,
                &dest.file,
                to,
                RenameFlags::NOREPLACE,
            )?)
        }
        #[cfg(windows)]
        {
            let script = if _entry.metadata()?.is_dir() {
                "$ErrorActionPreference = 'Stop'; [IO.Directory]::Move($env:ARDENT_FROM, $env:ARDENT_TO)"
            } else {
                "$ErrorActionPreference = 'Stop'; [IO.File]::Move($env:ARDENT_FROM, $env:ARDENT_TO)"
            };
            let output = crate::windows_access::powershell(script)?
                .env("ARDENT_FROM", self.path.join(from))
                .env("ARDENT_TO", dest.path.join(to))
                .output()?;
            if !output.status.success() {
                return Err(io::Error::other(
                    String::from_utf8_lossy(&output.stderr).trim(),
                ));
            }
            Ok(())
        }
        #[cfg(all(
            unix,
            not(any(target_vendor = "apple", target_os = "linux", target_os = "android"))
        ))]
        {
            let _ = (from, dest, to);
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "atomic no-replace rename unavailable",
            ))
        }
    }

    #[cfg(unix)]
    pub(in crate::sync) fn open(root: &Path, relative: &Path) -> io::Result<Self> {
        use rustix::fs::{self as posix, Mode, OFlags};
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let mut file = File::open(root)?;
        for part in relative.components() {
            file = File::from(posix::openat(
                &file,
                part.as_os_str(),
                flags,
                Mode::empty(),
            )?);
        }
        Ok(Self { file })
    }

    #[cfg(windows)]
    pub(in crate::sync) fn open(root: &Path, relative: &Path) -> io::Result<Self> {
        use std::os::windows::fs::MetadataExt;
        let mut path = root.to_owned();
        let mut pins = vec![crate::windows_access::pin_directory(root)?];
        for part in relative.components() {
            path.push(part);
            let dir = crate::windows_access::pin_directory(&path)?;
            if dir.metadata()?.file_attributes() & 0x400 != 0 {
                return Err(io::Error::other("tracked directory is a reparse point"));
            }
            pins.push(dir);
        }
        Ok(Self { path, pins })
    }

    // Path-based staging and ACL APIs must address the same directory as renameat.
    #[cfg(target_os = "macos")]
    pub(in crate::sync) fn pinned_path(&self) -> io::Result<PathBuf> {
        Ok(unix_metadata::inode_path(&self.file.metadata()?))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    pub(in crate::sync) fn pinned_path(&self) -> io::Result<PathBuf> {
        use std::os::fd::AsRawFd;
        Ok(Path::new("/dev/fd").join(self.file.as_raw_fd().to_string()))
    }

    #[cfg(windows)]
    pub(in crate::sync) fn pinned_path(&self) -> io::Result<PathBuf> {
        Ok(self.path.clone())
    }

    #[cfg(unix)]
    fn create_candidate(&self, _path: &Path, _reference: &Path) -> io::Result<File> {
        use rustix::fs::{self as posix, Mode, OFlags};
        Ok(File::from(posix::openat(
            &self.file,
            "candidate",
            OFlags::CREATE | OFlags::EXCL | OFlags::RDWR | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )?))
    }

    #[cfg(windows)]
    fn create_candidate(&self, path: &Path, reference: &Path) -> io::Result<File> {
        // CopyFileExW retains named streams, extended attributes and security resource properties.
        std::fs::copy(reference, path)?;
        let candidate = File::options().write(true).open(path)?;
        candidate.set_len(0)?;
        Ok(candidate)
    }

    pub(in crate::sync) fn file_id(&self) -> io::Result<FileIdentity> {
        FileIdentity::read(self.identity()?.as_file())
    }

    fn identity(&self) -> io::Result<Handle> {
        #[cfg(unix)]
        let file = &self.file;
        #[cfg(windows)]
        let file = self
            .pins
            .last()
            .ok_or_else(|| io::Error::other("missing directory pin"))?;
        Handle::from_file(file.try_clone()?)
    }

    fn revision(
        &self,
        name: &OsStr,
        expected: &[u8],
        locked: Option<&File>,
    ) -> io::Result<Revision> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        #[cfg(unix)]
        let (file, links) = {
            use rustix::fs::{self as posix, AtFlags, FileType, Mode, OFlags};
            let before = posix::statat(&self.file, name, AtFlags::SYMLINK_NOFOLLOW)?;
            if FileType::from_raw_mode(before.st_mode) != FileType::RegularFile {
                return Err(io::Error::other("expected a regular source file"));
            }
            #[cfg(target_os = "macos")]
            {
                // Darwin's _DELETE_OK checks the destination's delete ACL and immutable flag.
                let delete_ok = posix::Access::from_bits_retain(1 << 12);
                posix::accessat(&self.file, name, delete_ok, AtFlags::empty())?;
            }
            let file = File::from(posix::openat(
                &self.file,
                name,
                OFlags::RDWR | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW,
                Mode::empty(),
            )?);
            let metadata = file.metadata()?;
            if metadata.mode() & 0o7000 != 0 {
                return Err(io::Error::other(
                    "cannot replace a source file with special mode bits",
                ));
            }
            (file, metadata.nlink())
        };
        #[cfg(windows)]
        let (file, links) = {
            use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
            let path = self.path.join(name);
            // CopyFileEx requires a read-only source handle. Check write access while pinning this name.
            const GENERIC_WRITE: u32 = 0x4000_0000;
            const DELETE: u32 = 0x0001_0000;
            let writable = File::options()
                .access_mode(GENERIC_WRITE | DELETE)
                .share_mode(0x3)
                .custom_flags(0x00200000)
                .open(&path)?;
            let file = File::options()
                .read(true)
                .custom_flags(0x00200000)
                .open(&path)?;
            drop(writable);
            if file.metadata()?.file_attributes() & 0x400 != 0 {
                return Err(io::Error::other("tracked file is a reparse point"));
            }
            let links = winapi_util::file::information(&file)?.number_of_links();
            (file, links)
        };
        let metadata = file.metadata()?;
        let readonly = metadata.permissions().readonly();
        #[cfg(target_os = "macos")]
        let readonly = readonly && !unix_metadata::mode_overridden_by_acl(&metadata)?;
        if !metadata.is_file() || links != 1 || readonly {
            return Err(io::Error::other(
                "source must be a writable regular file with one link",
            ));
        }
        let stamp = FileStamp::read(&file)?;
        // Windows grants reads through the locking handle. The returned identity still comes from the live path.
        let mut reader = locked.unwrap_or(&file);
        reader.rewind()?;
        if stamp.len != expected.len() as u64
            || source::read(reader, stamp.len, MAX_SOURCE_BYTES)? != expected
        {
            return Err(stale());
        }
        Ok(Revision {
            identity: Handle::from_file(file)?,
            stamp,
            #[cfg(windows)]
            metadata: windows_metadata::MetadataStamp::read(&self.path.join(name), &metadata)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn node(path: &str, ty: &str, range: Range<usize>) -> Node {
        Node {
            path: path.into(),
            label: String::new(),
            kind: String::new(),
            named_sibling: None,
            type_tag: ty.into(),
            range,
            fingerprint: String::new(),
        }
    }

    #[test]
    fn only_a_new_direct_child_inside_the_insertion_is_accepted() {
        let path = "src.rs#impl Engine";
        let parent = node(path, "rust.inherent-impl", 0..14);
        let mut outline = Outline {
            nodes: vec![
                node(path, "rust.inherent-impl", 0..29),
                node("src.rs#impl Engine/fn reset", "rust.fn", 14..27),
                node("src.rs#impl Engine/fn reset/body", "rust.body", 25..27),
            ],
        };
        assert!(inserted_child(&outline, &parent, "rust.fn", 13..28).is_ok());
        assert!(inserted_child(&outline, &parent, "rust.fn", 18..28).is_err());
        assert!(inserted_child(&outline, &parent, "rust.body", 13..28).is_err());
        outline
            .nodes
            .push(node("src.rs#impl Engine/const X", "rust.const", 27..28));
        assert!(inserted_child(&outline, &parent, "rust.fn", 13..28).is_err());
        outline.nodes.remove(3);
        outline.nodes[1].path = String::from("src.rs#impl Other/fn reset");
        assert!(inserted_child(&outline, &parent, "rust.fn", 13..28).is_err());
    }

    #[test]
    fn insertion_may_renumber_siblings_but_cannot_adopt_them() {
        let parent = "a.md";
        let before = Outline {
            nodes: vec![
                node(parent, "markdown.file", 0..8),
                node("a.md#item.1", "markdown.item", 0..8),
            ],
        };
        let mut after = Outline {
            nodes: vec![
                node(parent, "markdown.file", 0..11),
                node("a.md#item.1", "markdown.item", 0..3),
                node("a.md#item.2", "markdown.item", 3..11),
            ],
        };
        let span = 0..3;
        assert_eq!(
            survivors(&before, &after, &after.nodes[1], &span, b"neworiginal").ok(),
            Some(BTreeMap::from([(
                "a.md#item.1".into(),
                "a.md#item.2".into()
            )]))
        );
        after.nodes[2].path = "a.md#item.1/item.1".into();
        assert!(survivors(&before, &after, &after.nodes[1], &span, b"neworiginal").is_err());
    }

    #[test]
    fn a_surviving_sibling_can_gain_spacing_but_cannot_gain_syntax() {
        let before = Outline {
            nodes: vec![
                node("a.md", "markdown.file", 0..8),
                node("a.md#item.1", "markdown.item", 0..8),
            ],
        };
        let after = Outline {
            nodes: vec![
                node("a.md", "markdown.file", 0..11),
                node("a.md#item.1", "markdown.item", 0..10),
                node("a.md#item.2", "markdown.item", 10..11),
            ],
        };
        let check = |bytes: &[u8]| survivors(&before, &after, &after.nodes[2], &(8..11), bytes);
        assert!(check(b"original \n!").is_ok());
        assert!(check(b"originalXX!").is_err());
    }

    #[test]
    fn a_shared_quote_prefix_must_match_the_existing_container() {
        let source = b"> 1) Old\n> 2) New\n";
        let previous = node("a#quote/list/item.1", "markdown.item", 2..11);
        let next = node("a#quote/list/item.2", "markdown.item", 11..18);
        assert!(shared_block_spacing(source, 9..11, &previous, &next));
        assert!(!shared_block_spacing(source, 8..12, &previous, &next));
        assert!(!shared_block_spacing(
            b"x 1) Old\n> 2) New\n",
            9..11,
            &previous,
            &next
        ));
    }

    #[test]
    fn byte_insertion_preserves_every_original_byte() -> io::Result<()> {
        let parent = node("a.rs#impl A", "rust.inherent-impl", 2..11);
        let bytes = b"\r\nimpl A {}\r\n";
        assert_eq!(
            insert(bytes, &parent, 10, b"fn go() {}")?,
            b"\r\nimpl A {fn go() {}}\r\n"
        );
        assert!(insert(bytes, &parent, 1, b"x").is_err());
        assert!(insert(bytes, &parent, 12, b"x").is_err());
        assert!(insert(bytes, &parent, 10, b"").is_err());
        Ok(())
    }

    #[test]
    fn rejects_changed_contents_and_replacement_with_identical_bytes() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = Path::new("source.rs");
        let file = root.path().join(path);
        fs::write(&file, b"one")?;
        let target = Target::open(root.path(), path, b"one")?;
        fs::write(&file, b"two")?;
        assert!(target.replace(b"one", b"edited").is_err());
        assert_eq!(fs::read(&file)?, b"two");
        fs::rename(&file, root.path().join("previous"))?;
        fs::write(&file, b"one")?;
        assert!(target.replace(b"one", b"edited").is_err());
        assert_eq!(fs::read(&file)?, b"one");
        assert!(Target::open(root.path(), Path::new("../source.rs"), b"one").is_err());
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn rejects_a_changed_windows_dacl_before_publication() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let relative = Path::new("source.rs");
        let path = root.path().join(relative);
        fs::write(&path, b"source")?;
        let target = Target::open(root.path(), relative, b"source")?;
        let script = r#"
            $ErrorActionPreference = 'Stop'
            $file = [IO.FileInfo]::new($env:ARDENT_SOURCE_PATH)
            $acl = $file.GetAccessControl()
            $acl.SetAccessRuleProtection($true, $true)
            $file.SetAccessControl($acl)
        "#;
        let change = crate::windows_access::powershell(script)?
            .env("ARDENT_SOURCE_PATH", &path)
            .output()?;
        assert!(
            change.status.success(),
            "{}",
            String::from_utf8_lossy(&change.stderr)
        );
        assert!(target.replace(b"source", b"edited").is_err());
        assert_eq!(fs::read(path)?, b"source");
        Ok(())
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn refuses_source_file_flags_missing_from_the_candidate() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let relative = Path::new("source.rs");
        let path = root.path().join(relative);
        fs::write(&path, b"source")?;
        #[cfg(target_os = "macos")]
        {
            let status = std::process::Command::new("/usr/bin/chflags")
                .arg("nodump")
                .arg(&path)
                .status()?;
            assert!(status.success());
        }
        #[cfg(target_os = "linux")]
        {
            use rustix::fs::{self as posix, IFlags};
            use rustix::io::Errno;
            let file = File::open(&path)?;
            let flags = match posix::ioctl_getflags(&file) {
                Ok(flags) => flags,
                Err(Errno::NOTTY | Errno::NOTSUP) => return Ok(()),
                Err(err) => return Err(err.into()),
            };
            match posix::ioctl_setflags(&file, flags | IFlags::NODUMP) {
                Ok(()) => {}
                Err(Errno::NOTTY | Errno::NOTSUP) => return Ok(()),
                Err(err) => return Err(err.into()),
            }
        }
        let target = Target::open(root.path(), relative, b"source")?;
        assert!(target.replace(b"source", b"edited").is_err());
        assert_eq!(fs::read(path)?, b"source");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn staging_still_addresses_the_open_directory_after_a_rename() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let original = root.path().join("original");
        let moved = root.path().join("moved");
        fs::create_dir(&original)?;
        let pinned = Directory::open(root.path(), Path::new("original"))?;
        fs::rename(&original, &moved)?;
        fs::create_dir(&original)?;

        let stage = Stage::new(&pinned.pinned_path()?)?;
        let candidate_dir = Directory::open(stage.path(), Path::new(""))?;
        let name = candidate_dir.pinned_path()?.join("candidate");
        candidate_dir
            .create_candidate(&name, &name)?
            .write_all(b"staged")?;
        assert_eq!(fs::read(name)?, b"staged");
        assert_eq!(original.read_dir()?.count(), 0);
        assert_eq!(moved.read_dir()?.count(), 1);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn preserves_access_and_rejects_linked_or_read_only_targets() -> io::Result<()> {
        use std::os::unix::fs::{self as unix, PermissionsExt};
        let root = tempfile::tempdir()?;
        let relative = Path::new("sub/source.rs");
        let file = root.path().join(relative);
        let dir = root.path().join("sub");
        fs::create_dir(&dir)?;
        fs::write(&file, b"first")?;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640))?;
        Target::open(root.path(), relative, b"first")?.replace(b"first", b"second")?;
        assert_eq!(fs::read(&file)?, b"second");
        assert_eq!(file.metadata()?.permissions().mode() & 0o777, 0o640);
        fs::hard_link(&file, root.path().join("hard.rs"))?;
        assert!(Target::open(root.path(), relative, b"second").is_err());
        fs::remove_file(root.path().join("hard.rs"))?;
        unix::symlink(&file, root.path().join("link.rs"))?;
        assert!(Target::open(root.path(), Path::new("link.rs"), b"second").is_err());
        let target = Target::open(root.path(), relative, b"second")?;
        let moved = root.path().join("moved");
        fs::rename(&dir, &moved)?;
        unix::symlink(&moved, &dir)?;
        assert!(target.replace(b"second", b"third").is_err());
        assert!(Target::open(root.path(), relative, b"second").is_err());
        fs::set_permissions(&file, fs::Permissions::from_mode(0o400))?;
        assert!(Target::open(root.path(), Path::new("moved/source.rs"), b"second").is_err());
        assert_eq!(fs::read(&file)?, b"second");
        Ok(())
    }
}
