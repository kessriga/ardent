//! Paths inside a project's `.ardent/` directory and the atomic write into it, as the spec `ardent-layout` defines them.

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use tempfile::NamedTempFile;

mod shared;
#[cfg(unix)]
pub use shared::inherit_directory_access;
pub use shared::{create_shared_dir, open_lock, publish_directory, shared_temp_file};

/// Name of the directory that marks a project root and holds all Ardent data.
pub const ARDENT_DIR: &str = ".ardent";
/// Durable storage for sources captured between the two steps of a reviewed workspace move.
pub const WORKSPACE_MOVES_DIR: &str = ".workspace-moves";
/// Git exclusions installed with a new project.
pub const PROJECT_GITIGNORE: &[u8] =
    b"/cache/\n/.pending-workspace-edit.yaml\n/.workspace-moves/\n";
/// Derived data, relative to `.ardent/`. Git ignores it, and Ardent rebuilds it when it is missing.
pub const CACHE_DIR: &str = "cache";
/// Temporary files of atomic writes, relative to `cache/`.
const TMP_DIR: &str = "tmp";
/// Derived data per source file, relative to `.ardent/`.
pub const FILES_DIR: &str = "cache/files";
/// The name of a structure file in the directory of its source file under `cache/files/`.
pub const STRUCTURE_FILE: &str = "structure.yaml";
/// The lock that a sync holds, relative to `.ardent/`.
pub const LOCK_FILE: &str = "cache/lock";

/// The path of the structure file of `source_path`, relative to `.ardent/`.
pub fn structure_path(source_path: &str) -> String {
    format!("{FILES_DIR}/{source_path}/{STRUCTURE_FILE}")
}

/// Identifies the directory whose entry changed, even if its name is reused before a retry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedDirectory {
    path: PathBuf,
    #[cfg(unix)]
    identity: (u64, u64),
}

impl PublishedDirectory {
    pub fn capture(path: &Path) -> io::Result<Self> {
        Self::from_metadata(path, &fs::metadata(path)?)
    }

    pub fn from_metadata(path: &Path, metadata: &fs::Metadata) -> io::Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;

        if !metadata.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        Ok(Self {
            path: path.to_owned(),
            #[cfg(unix)]
            identity: (metadata.dev(), metadata.ino()),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn sync(&self) -> Result<(), DirectorySync> {
        self.sync_at(&self.path).map_err(|source| DirectorySync {
            directory: self.clone(),
            source,
        })
    }

    #[cfg(unix)]
    pub fn sync_at(&self, path: &Path) -> io::Result<()> {
        use rustix::fs::{self as posix, Mode, OFlags};
        use std::os::unix::fs::MetadataExt;

        let file = fs::File::from(posix::open(
            path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
        let metadata = file.metadata()?;
        if (metadata.dev(), metadata.ino()) != self.identity {
            return Err(io::Error::other("The saved directory was replaced."));
        }
        file.sync_all()
    }

    #[cfg(not(unix))]
    pub fn sync_at(&self, path: &Path) -> io::Result<()> {
        sync_dir(path)
    }
}

/// The change is visible, but the filesystem has not confirmed that it will survive a crash.
#[derive(Debug, thiserror::Error)]
#[error("Could not sync directory {}. {source}", directory.path().display())]
pub struct DirectorySync {
    pub directory: PublishedDirectory,
    #[source]
    pub source: io::Error,
}

impl From<DirectorySync> for io::Error {
    fn from(error: DirectorySync) -> Self {
        Self::new(error.source.kind(), error)
    }
}

/// A replacement could not safely restore the displaced file.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct RecoveryRequired(pub String);

/// Writes `contents` to `relative_path` inside `ardent_dir` through a temporary file in `cache/tmp/`, so that the
/// target file has either its old or its new content, even after a crash or a power loss. Creates `cache/tmp/` and the
/// parent directories of the target when they are missing. The file gets the permissions that `fs::write` gives a new
/// file.
///
/// `relative_path` often derives from a source path in a cloned repository, so it must consist of normal names only:
/// an absolute path or a `..` fails with `InvalidInput`. A symlink on the way to the target fails as `create_dir`
/// describes. A missing `ardent_dir` fails with `NotFound`, and the call then creates nothing.
pub fn write_atomic(
    ardent_dir: &Path,
    relative_path: impl AsRef<Path>,
    contents: &[u8],
) -> io::Result<()> {
    write_atomic_with(ardent_dir, relative_path, contents, create_temp_file)
}

/// Obtain a staged file under the supplied temporary directory before writing and publishing its contents.
pub fn write_atomic_with(
    ardent_dir: &Path,
    relative_path: impl AsRef<Path>,
    contents: &[u8],
    stage: impl FnOnce(&Path) -> io::Result<NamedTempFile>,
) -> io::Result<()> {
    write_atomic_checked(ardent_dir, relative_path, contents, stage, || Ok(()))
}

/// Publish a staged file only if the caller's revision check still passes after flushing its contents.
pub fn write_atomic_checked(
    ardent_dir: &Path,
    relative_path: impl AsRef<Path>,
    contents: &[u8],
    stage: impl FnOnce(&Path) -> io::Result<NamedTempFile>,
    check_revision: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    publish_checked(
        ardent_dir,
        relative_path.as_ref(),
        contents,
        stage,
        check_revision,
        |file, path| file.persist(path).map_err(|e| e.error),
    )
}

/// Create a file without replacing a concurrent writer's revision, even after the final check.
pub fn create_atomic_checked(
    ardent_dir: &Path,
    relative_path: &Path,
    contents: &[u8],
    stage: impl FnOnce(&Path) -> io::Result<NamedTempFile>,
    check_revision: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    publish_checked(
        ardent_dir,
        relative_path,
        contents,
        stage,
        check_revision,
        |file, path| file.persist_noclobber(path).map_err(|e| e.error),
    )
}

fn publish_checked(
    ardent_dir: &Path,
    relative_path: &Path,
    contents: &[u8],
    stage: impl FnOnce(&Path) -> io::Result<NamedTempFile>,
    check_revision: impl FnOnce() -> io::Result<()>,
    publish: impl FnOnce(NamedTempFile, &Path) -> io::Result<fs::File>,
) -> io::Result<()> {
    let relative_path = checked_relative_path(relative_path)?;
    let target = ardent_dir.join(relative_path);
    if !fs::metadata(ardent_dir)?.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            format!("{} is not a directory", ardent_dir.display()),
        ));
    }
    let tmp_dir = create_real_dirs(ardent_dir, &Path::new(CACHE_DIR).join(TMP_DIR))?;
    if let Some(parent) = relative_path.parent() {
        create_real_dirs(ardent_dir, parent)?;
    }
    let mut file = stage(&tmp_dir)?;
    file.write_all(contents)?;
    file.as_file().sync_all()?;
    let parent = target
        .parent()
        .map(PublishedDirectory::capture)
        .transpose()?;
    check_revision()?;
    publish(file, &target)?;
    if let Some(parent) = parent {
        parent.sync()?;
    }
    Ok(())
}

/// Removes the empty `cache/tmp/` and `cache/` that `write_atomic` leaves behind, for a `.ardent/` that must not hold a
/// cache yet. Fails when either directory is not empty.
pub fn remove_empty_cache(ardent_dir: &Path) -> io::Result<()> {
    fs::remove_dir(tmp_dir(ardent_dir))?;
    fs::remove_dir(ardent_dir.join(CACHE_DIR))?;
    sync_dir(ardent_dir)
}

/// Creates the directory `relative_path` inside `ardent_dir` and each of its missing parents, and returns its path.
/// Fails with `NotADirectory` when one of them exists as a symlink or a file: a cloned repository can commit a symlink
/// into `.ardent/`, and Ardent would then write and delete files outside the project. Each error names the directory
/// that failed.
pub fn create_dir(ardent_dir: &Path, relative_path: &str) -> io::Result<PathBuf> {
    create_real_dirs(ardent_dir, checked_relative_path(Path::new(relative_path))?)
}

fn create_real_dirs(ardent_dir: &Path, relative_path: &Path) -> io::Result<PathBuf> {
    let cache = ardent_dir.join(CACHE_DIR);
    let tmp = cache.join(TMP_DIR);
    let mut dir = ardent_dir.to_path_buf();
    for part in relative_path.components() {
        dir.push(part);
        let created = if dir == cache || dir == tmp || dir == ardent_dir.join(WORKSPACE_MOVES_DIR) {
            create_shared_dir(&dir)
        } else {
            fs::create_dir(&dir)
        };
        match created {
            Ok(()) => {
                if let Some(parent) = dir.parent() {
                    sync_dir(parent)?;
                }
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(at(&dir, err)),
        }
        if !fs::symlink_metadata(&dir)
            .map_err(|err| at(&dir, err))?
            .is_dir()
        {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                format!("{} is a symlink or a file, not a directory", dir.display()),
            ));
        }
    }
    Ok(dir)
}

/// `err` with `path` in front of its message, because an `io::Error` from std does not name the path.
fn at(path: &Path, err: io::Error) -> io::Error {
    io::Error::new(err.kind(), format!("{}: {err}", path.display()))
}

fn tmp_dir(ardent_dir: &Path) -> PathBuf {
    ardent_dir.join(CACHE_DIR).join(TMP_DIR)
}

fn checked_relative_path(path: &Path) -> io::Result<&Path> {
    let mut components = path.components().peekable();
    if components.peek().is_some() && components.all(|c| matches!(c, Component::Normal(_))) {
        Ok(path)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{path:?} is not a relative path inside .ardent/"),
        ))
    }
}

/// `tempfile` creates files with mode 0o600; 0o666 minus the umask is what `fs::write` gives a new file.
#[cfg(unix)]
fn create_temp_file(tmp_dir: &Path) -> io::Result<NamedTempFile> {
    use std::os::unix::fs::PermissionsExt;

    use tempfile::Builder;

    Builder::new()
        .permissions(fs::Permissions::from_mode(0o666))
        .tempfile_in(tmp_dir)
}

#[cfg(not(unix))]
fn create_temp_file(tmp_dir: &Path) -> io::Result<NamedTempFile> {
    NamedTempFile::new_in(tmp_dir)
}

/// Makes a rename or removal in `dir` survive a power loss.
#[cfg(unix)]
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    fs::File::open(dir)?.sync_all()
}

/// Windows cannot open a directory with `File::open`, and std has no other way to flush one.
#[cfg(not(unix))]
pub fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir_is_empty(ardent_dir: &Path) -> io::Result<bool> {
        Ok(fs::read_dir(tmp_dir(ardent_dir))?.next().is_none())
    }

    #[test]
    fn writes_a_new_file() -> io::Result<()> {
        let ardent_dir = tempfile::tempdir()?;
        write_atomic(ardent_dir.path(), "config.yaml", b"schema: 1\n")?;
        assert_eq!(
            fs::read(ardent_dir.path().join("config.yaml"))?,
            b"schema: 1\n"
        );
        assert!(tmp_dir_is_empty(ardent_dir.path())?);
        Ok(())
    }

    #[test]
    fn creation_preserves_a_file_saved_after_the_check() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("view.yaml");
        let result = create_atomic_checked(
            dir.path(),
            Path::new("view.yaml"),
            b"draft",
            create_temp_file,
            || fs::write(&path, b"external edit"),
        );
        assert_eq!(
            result.expect_err("replaced concurrent save").kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(path)?, b"external edit");
        Ok(())
    }

    #[test]
    fn an_external_change_during_staging_survives_a_rejected_write() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("view.yaml");
        fs::write(&path, b"original")?;
        let result = write_atomic_checked(
            dir.path(),
            "view.yaml",
            b"draft",
            |tmp| {
                fs::write(&path, b"external edit")?;
                create_temp_file(tmp)
            },
            || {
                if fs::read(&path)? != b"original" {
                    return Err(io::Error::other("changed during staging"));
                }
                Ok(())
            },
        );
        assert_eq!(
            result.expect_err("overwrote changed view").to_string(),
            "changed during staging"
        );
        assert_eq!(fs::read(&path)?, b"external edit");
        assert!(tmp_dir_is_empty(dir.path())?);
        Ok(())
    }

    #[test]
    fn replaces_an_existing_file() -> io::Result<()> {
        let ardent_dir = tempfile::tempdir()?;
        fs::write(ardent_dir.path().join("config.yaml"), b"old")?;
        write_atomic(ardent_dir.path(), "config.yaml", b"new")?;
        assert_eq!(fs::read(ardent_dir.path().join("config.yaml"))?, b"new");
        assert!(tmp_dir_is_empty(ardent_dir.path())?);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn gives_a_new_file_the_permissions_of_fs_write() -> io::Result<()> {
        let ardent_dir = tempfile::tempdir()?;
        fs::write(ardent_dir.path().join("plain"), b"")?;
        write_atomic(ardent_dir.path(), "atomic", b"")?;
        let mode = |name: &str| fs::metadata(ardent_dir.path().join(name)).map(|m| m.permissions());
        assert_eq!(mode("atomic")?, mode("plain")?);
        Ok(())
    }

    #[test]
    fn creates_the_parent_directories_of_the_target() -> io::Result<()> {
        let ardent_dir = tempfile::tempdir()?;
        let target = "cache/files/src/engine.rs/structure.yaml";
        write_atomic(ardent_dir.path(), target, b"schema: 1\n")?;
        assert_eq!(fs::read(ardent_dir.path().join(target))?, b"schema: 1\n");
        Ok(())
    }

    #[test]
    fn rejects_paths_that_leave_the_ardent_dir() -> io::Result<()> {
        let outer = tempfile::tempdir()?;
        let ardent_dir = outer.path().join(".ardent");
        fs::create_dir(&ardent_dir)?;
        let absolute = outer.path().join("absolute");
        for path in [
            "../escape",
            "views/../../escape",
            "",
            absolute.to_str().unwrap_or_default(),
        ] {
            let err = write_atomic(&ardent_dir, path, b"").err();
            assert_eq!(
                err.map(|e| e.kind()),
                Some(io::ErrorKind::InvalidInput),
                "{path:?}"
            );
        }
        assert!(!outer.path().join("escape").exists());
        assert!(!absolute.exists());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn refuses_to_write_through_a_symlink() -> io::Result<()> {
        use std::os::unix::fs as unix_fs;

        let outer = tempfile::tempdir()?;
        let ardent_dir = outer.path().join(".ardent");
        let outside = outer.path().join("outside");
        fs::create_dir_all(ardent_dir.join("cache"))?;
        fs::create_dir(&outside)?;
        unix_fs::symlink(&outside, ardent_dir.join("cache/files"))?;
        let err = write_atomic(&ardent_dir, "cache/files/a.md/structure.yaml", b"").err();
        assert_eq!(err.map(|e| e.kind()), Some(io::ErrorKind::NotADirectory));
        let err = create_dir(&ardent_dir, "cache/files").err();
        assert_eq!(err.map(|e| e.kind()), Some(io::ErrorKind::NotADirectory));
        assert_eq!(fs::read_dir(&outside)?.count(), 0);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn names_the_directory_that_failed() -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let ardent_dir = tempfile::tempdir()?;
        fs::set_permissions(ardent_dir.path(), fs::Permissions::from_mode(0o555))?;
        let err = create_dir(ardent_dir.path(), "cache/files").err();
        fs::set_permissions(ardent_dir.path(), fs::Permissions::from_mode(0o755))?;
        let message = err.map(|e| e.to_string()).unwrap_or_default();
        let cache = ardent_dir.path().join("cache");
        assert!(
            message.starts_with(&format!("{}: ", cache.display())),
            "{message}"
        );
        Ok(())
    }

    #[test]
    fn creates_a_directory_and_its_parents() -> io::Result<()> {
        let ardent_dir = tempfile::tempdir()?;
        let dir = create_dir(ardent_dir.path(), "cache/files")?;
        assert_eq!(dir, ardent_dir.path().join("cache/files"));
        assert!(dir.is_dir());
        assert_eq!(create_dir(ardent_dir.path(), "cache/files")?, dir);
        Ok(())
    }

    #[test]
    fn creates_nothing_when_the_ardent_dir_is_missing() -> io::Result<()> {
        let outer = tempfile::tempdir()?;
        let missing = outer.path().join(".ardent");
        let err = write_atomic(&missing, "config.yaml", b"").err();
        assert_eq!(err.map(|e| e.kind()), Some(io::ErrorKind::NotFound));
        assert!(!missing.exists());
        Ok(())
    }

    #[test]
    fn removes_the_empty_cache() -> io::Result<()> {
        let ardent_dir = tempfile::tempdir()?;
        write_atomic(ardent_dir.path(), "config.yaml", b"schema: 1\n")?;
        remove_empty_cache(ardent_dir.path())?;
        let names: Vec<_> = fs::read_dir(ardent_dir.path())?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<io::Result<_>>()?;
        assert_eq!(names, ["config.yaml"]);
        Ok(())
    }
}
