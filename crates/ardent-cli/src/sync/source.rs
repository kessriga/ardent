use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path};

use super::actions::PreparedEdit;
use super::source_insertion::{Directory, FileIdentity, Target};
use ardent_core::layout::{DirectorySync, PublishedDirectory};
use ardent_core::properties::SaveError;

pub(crate) fn file_revision(file: &File, digest: &str) -> io::Result<String> {
    Ok(FileIdentity::read(file)?.revision(digest))
}

pub(super) fn content_revision(file: &File, active: &dyn Fn() -> bool) -> io::Result<String> {
    let mut buffer = [0; 32 * 1024];
    let mut hash = blake3::Hasher::new();
    let before = file.metadata()?;
    let mut reader = file.take(before.len());
    while reader.limit() != 0 {
        if !active() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Source revision check cancelled",
            ));
        }
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            return Err(io::Error::other("Source changed during revision check"));
        }
        hash.update(&buffer[..count]);
    }
    let after = file.metadata()?;
    if before.len() != after.len() || before.modified()? != after.modified()? {
        return Err(io::Error::other("Source changed during revision check"));
    }
    Ok(hash.finalize().to_hex().to_string())
}

/// Recheck the file object and the original bytes before replacing an explicitly opened source.
pub(crate) fn replace_opened(
    path: &Path,
    file: &File,
    original: &[u8],
    edit: &PreparedEdit,
    before_write: impl FnOnce() -> io::Result<()>,
) -> Result<(), SaveError> {
    let root = path
        .parent()
        .ok_or_else(|| io::Error::other("missing source directory"))?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("missing source name"))?;
    let target = Target::open(root, Path::new(name), original)?;
    if target.identity()? != FileIdentity::read(file)? {
        return Err(io::Error::other("The source file was replaced. Reopen the file.").into());
    }
    if original == edit.bytes {
        before_write()?;
        return target.verify(original).map_err(Into::into);
    }
    let staged = target.stage(&edit.bytes)?;
    let parent = target.publication_directory()?;
    staged.publish_checked(&target, original, before_write)?;
    target
        .sync_published_parent(parent)
        .map_err(|error| SaveError::DirectorySync {
            node_path: Some(edit.path.clone()),
            error,
        })
}

/// Pin the directory again after the original replacement handle has been released.
pub(crate) fn retry_directory(
    root: &Path,
    directory: &PublishedDirectory,
    node: Option<&str>,
) -> Result<(), SaveError> {
    let flush = || {
        let relative = directory
            .path()
            .strip_prefix(root)
            .ok()
            .filter(|path| {
                path.components()
                    .all(|part| matches!(part, Component::Normal(_)))
            })
            .ok_or_else(|| io::Error::other("The saved directory is outside this project."))?;
        let parent = Directory::open(root, relative)?;
        directory.sync_at(&parent.pinned_path()?)
    };
    flush().map_err(|source| SaveError::DirectorySync {
        node_path: node.map(str::to_owned),
        error: DirectorySync {
            directory: directory.clone(),
            source,
        },
    })
}

/// A tracked path can change type after discovery. Open it without waiting for a pipe writer,
/// then check the handle that the caller will actually read.
pub(crate) fn open_regular(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use rustix::fs::OFlags;
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(OFlags::NONBLOCK.bits() as i32);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    Ok(file)
}

/// Read the full source for a scan or preview, returning an error if it exceeds `limit` bytes.
/// Pass the observed file size in `size` for an early size check.
pub(crate) fn read(mut file: impl Read, size: u64, limit: usize) -> io::Result<Vec<u8>> {
    let too_large = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("source exceeds the {limit}-byte scanner limit"),
        )
    };
    if size > limit as u64 {
        return Err(too_large());
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.by_ref().take(limit as u64).read_to_end(&mut bytes)?;
    // The file may have grown since the metadata check.
    if bytes.len() == limit && file.read(&mut [0])? != 0 {
        return Err(too_large());
    }
    Ok(bytes)
}

/// Read a bounded regular file through real directories beneath the supplied root.
pub(super) fn read_relative(root: &Path, relative: &Path) -> io::Result<Vec<u8>> {
    let mut path = root.to_owned();
    for part in relative.parent().into_iter().flat_map(Path::components) {
        path.push(part);
        if !path.symlink_metadata()?.is_dir() {
            return Err(io::Error::other(format!(
                "{} is not a directory",
                path.display()
            )));
        }
    }
    let path = root.join(relative);
    if !path.symlink_metadata()?.is_file() {
        return Err(io::Error::other("expected a regular file"));
    }
    let file = open_regular(&path)?;
    let size = file.metadata()?.len();
    read(file, size, ardent_format::MAX_SOURCE_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn regular_file_reads_are_nonblocking_and_reject_other_file_types() -> io::Result<()> {
        use rustix::fs::{self, OFlags};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("notes.md");
        File::create(&path)?;
        let source = open_regular(&path)?;
        assert!(fs::fcntl_getfl(&source)?.contains(OFlags::NONBLOCK));
        let pipe = dir.path().join("pipe");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&pipe)
                .status()?
                .success()
        );
        assert_eq!(
            open_regular(&pipe).expect_err("named pipe").kind(),
            io::ErrorKind::InvalidInput
        );
        Ok(())
    }

    #[test]
    fn accepts_the_exact_limit_and_checks_for_growth_after_stat() -> io::Result<()> {
        assert_eq!(read(&b"abc"[..], 1, 3)?, b"abc");
        let mut grown = &b"abcdef"[..];
        let error = read(&mut grown, 1, 3).expect_err("source grew past the limit");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(grown, b"ef");
        Ok(())
    }
}
