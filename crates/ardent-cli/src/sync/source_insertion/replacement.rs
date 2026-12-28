//! Preserve the file actually displaced by publication until its revision has been verified.
use std::ffi::OsStr;
#[cfg(windows)]
use std::fs;
use std::fs::File;
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};

use ardent_core::layout::{self, RecoveryRequired};
use ardent_core::structure;
use ardent_format::MAX_SOURCE_BYTES;

use super::{Directory, FileIdentity, Stage, Target, source, stale};
use crate::sync::actions::{AuthorizedEdit, TagRevisions};

const CANDIDATE: &str = "candidate";

#[derive(PartialEq, Eq)]
pub(in crate::sync) struct Access {
    #[cfg(unix)]
    unix: (u32, u32, u32, u64),
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "android"))]
    extended: super::unix_metadata::Stamp,
    #[cfg(windows)]
    windows: super::windows_metadata::MetadataStamp,
}

impl Access {
    /// Compare metadata only for the revision read from this same open file.
    pub(in crate::sync) fn for_revision(
        root: &Path,
        path: &Path,
        digest: &str,
    ) -> io::Result<Self> {
        let file = super::open_project_file(root, path)?;
        let bytes = source::read(&file, file.metadata()?.len(), MAX_SOURCE_BYTES)?;
        if structure::content_hash(&bytes) != digest {
            return Err(stale());
        }
        Self::read(&root.join(path), &file)
    }

    pub(in crate::sync) fn read(_path: &Path, file: &File) -> io::Result<Self> {
        let metadata = file.metadata()?;
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            #[cfg(unix)]
            unix: (
                metadata.mode(),
                metadata.uid(),
                metadata.gid(),
                metadata.nlink(),
            ),
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "android"))]
            extended: super::unix_metadata::Stamp::read(file)?,
            #[cfg(windows)]
            windows: super::windows_metadata::MetadataStamp::read(_path, &metadata)?,
        })
    }
}

pub(in crate::sync) struct Replacement {
    pub(in crate::sync) identity: FileIdentity,
    pub(super) digest: blake3::Hash,
    pub(super) access: Access,
    pub(super) staging_dir: Directory,
    pub(super) stage: Stage,
}

#[derive(Clone, Copy)]
enum Publication<'a> {
    Project(&'a dyn Fn() -> io::Result<()>),
    SingleFile,
}

/// Constructed and consumed under the same source lock. The checked replacement is single-use.
struct ValidatedChange<'a> {
    replacement: Replacement,
    target: &'a Target<'a>,
    original: &'a [u8],
    old: FileIdentity,
    digest: blake3::Hash,
}

impl<'a> ValidatedChange<'a> {
    fn new(
        replacement: Replacement,
        target: &'a Target<'a>,
        original: &'a [u8],
        before_write: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<Self> {
        let file = target.revision.identity.as_file();
        target.verify_against(original, Some(file))?;
        let old = FileIdentity::read(file)?;
        let digest = blake3::hash(original);
        before_write()?;
        Ok(Self {
            replacement,
            target,
            original,
            old,
            digest,
        })
    }

    fn publish(
        self,
        publication: Publication<'_>,
        capture: impl FnOnce(&Replacement) -> io::Result<&'static str>,
    ) -> io::Result<Stage> {
        let Self {
            replacement,
            target,
            original,
            old,
            digest,
        } = self;
        let file = target.revision.identity.as_file();
        // An exchange and its fallback each need a fresh check. Authorization is consumed once.
        if let Publication::Project(check) = publication {
            check()?;
            target.recheck_source()?;
        }
        let displaced = match capture(&replacement) {
            Ok(displaced) => displaced,
            Err(error) if exchange_unavailable(&error) => {
                let Publication::Project(check) = publication else {
                    return Err(replacement.capture_error(target, "original", error));
                };
                // A failed Windows replacement may already have merged metadata into the candidate.
                if !matches_file(
                    &replacement.stage.path().join(CANDIDATE),
                    replacement.identity,
                    replacement.digest,
                    &replacement.access,
                    None,
                )? {
                    return Err(stale());
                }
                target.verify_against(original, Some(file))?;
                check()?;
                target.recheck_source()?;
                replacement.rename_candidate(target)?;
                return Ok(replacement.stage);
            }
            Err(error) => return Err(replacement.capture_error(target, "original", error)),
        };
        let path = replacement.stage.path().join(displaced);
        if matches_file(&path, old, digest, &replacement.access, Some(file)).unwrap_or(false) {
            return Ok(replacement.stage);
        }
        replacement.restore(target, displaced)
    }
}

impl Replacement {
    /// Install a staged copy with the original metadata, leaving any concurrent arrival intact.
    pub(in crate::sync) fn publish_new(self, root: &Path, path: &Path) -> io::Result<()> {
        let directory = Directory::open(root, path.parent().ok_or_else(stale)?)?;
        let destination = path.file_name().ok_or_else(stale)?;
        let name = OsStr::new(CANDIDATE);
        let entry = self.staging_dir.open_entry(name)?;
        if !matches_file(
            &self.stage.path().join(CANDIDATE),
            self.identity,
            self.digest,
            &self.access,
            None,
        )? {
            return Err(stale());
        }
        self.staging_dir
            .move_noreplace(name, &directory, destination, &entry)?;
        layout::sync_dir(&directory.pinned_path()?)
    }

    /// Promote only a fully written candidate from the cache into private recovery storage.
    pub(in crate::sync) fn retain_for_exchange(mut self, storage: &Directory) -> io::Result<Self> {
        let stage = Stage::new(&storage.pinned_path()?)?;
        let directory = Directory::open(stage.path(), Path::new(""))?;
        let name = OsStr::new(CANDIDATE);
        let entry = self.staging_dir.open_entry(name)?;
        self.staging_dir
            .move_noreplace(name, &directory, name, &entry)?;
        if !matches_file(
            &stage.path().join(CANDIDATE),
            self.identity,
            self.digest,
            &self.access,
            None,
        )? {
            return Err(stale());
        }
        self.staging_dir = directory;
        self.stage = stage;
        Ok(self)
    }

    /// Preserve the candidate name across a crash before recording an intent to exchange it.
    pub(in crate::sync) fn durable_candidate(&self, parent: &Path) -> io::Result<PathBuf> {
        layout::sync_dir(self.stage.path())?;
        layout::sync_dir(parent)?;
        let stage = self
            .stage
            .path()
            .strip_prefix(parent)
            .map_err(io::Error::other)?;
        Ok(stage.join(CANDIDATE))
    }

    /// Atomic exchange leaves the displaced file at the candidate name on Unix. ReplaceFileW uses its backup name.
    pub(in crate::sync) fn displaced_path(candidate: &Path) -> PathBuf {
        #[cfg(windows)]
        return candidate.with_file_name("original");
        #[cfg(unix)]
        candidate.to_owned()
    }

    #[cfg(test)]
    pub(in crate::sync) fn publish(self, target: &Target<'_>, original: &[u8]) -> io::Result<()> {
        self.publish_project(target, original, || Ok(()), &|| Ok(()))
    }

    pub(in crate::sync) fn publish_project_checked<'a>(
        self,
        target: &Target<'_>,
        original: &[u8],
        authorize: impl FnOnce() -> io::Result<AuthorizedEdit<'a>>,
    ) -> io::Result<Option<TagRevisions>> {
        let staged = self.digest;
        let mut published = None;
        self.publish_project(
            target,
            original,
            || {
                published = authorize()?.consume(staged)?;
                Ok(())
            },
            &|| Ok(()),
        )?;
        Ok(published)
    }

    pub(super) fn publish_project(
        self,
        target: &Target<'_>,
        original: &[u8],
        authorize: impl FnOnce() -> io::Result<()>,
        check: &dyn Fn() -> io::Result<()>,
    ) -> io::Result<()> {
        self.publish_using(
            target,
            original,
            Publication::Project(check),
            authorize,
            |staged| staged.capture(target, CANDIDATE, "original"),
        )
        .map(drop)
    }

    pub(in crate::sync) fn publish_checked(
        self,
        target: &Target<'_>,
        original: &[u8],
        before_write: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        self.publish_checked_retained(target, original, before_write)
            .map(drop)
    }

    /// Keep the verified displaced original until the caller durably records completion.
    pub(in crate::sync) fn publish_checked_retained(
        self,
        target: &Target<'_>,
        original: &[u8],
        before_write: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<Stage> {
        self.publish_using(
            target,
            original,
            Publication::SingleFile,
            before_write,
            |staged| staged.capture(target, CANDIDATE, "original"),
        )
    }

    fn publish_using(
        self,
        target: &Target<'_>,
        original: &[u8],
        publication: Publication<'_>,
        before_write: impl FnOnce() -> io::Result<()>,
        capture: impl FnOnce(&Self) -> io::Result<&'static str>,
    ) -> io::Result<Stage> {
        let file = target.revision.identity.as_file();
        file.try_lock().map_err(io::Error::from)?;
        let result = ValidatedChange::new(self, target, original, before_write)
            .and_then(|change| change.publish(publication, capture));
        let _ = file.unlock();
        result
    }

    #[cfg(unix)]
    fn rename_candidate(&self, target: &Target<'_>) -> io::Result<()> {
        rustix::fs::renameat(
            &self.staging_dir.file,
            CANDIDATE,
            &target.directory.file,
            target.name,
        )?;
        Ok(())
    }

    #[cfg(windows)]
    fn rename_candidate(&self, target: &Target<'_>) -> io::Result<()> {
        fs::rename(
            self.staging_dir.path.join(CANDIDATE),
            target.directory.path.join(target.name),
        )
    }

    fn restore(self, target: &Target<'_>, displaced: &'static str) -> io::Result<Stage> {
        #[cfg(unix)]
        let published_access = &self.access;
        #[cfg(windows)]
        let published_access = {
            let path = self.stage.path().join(displaced);
            let captured = path.symlink_metadata().and_then(|metadata| {
                super::windows_metadata::MetadataStamp::read(&path, &metadata)
            });
            let Ok(captured) = captured else {
                return Err(self.retain(target, stale()));
            };
            &Access {
                windows: captured.merged_into(&self.access.windows),
            }
        };
        let live = target
            .directory
            .pinned_path()
            .map(|dir| dir.join(target.name));
        if !live
            .and_then(|path| {
                matches_file(&path, self.identity, self.digest, published_access, None)
            })
            .unwrap_or(false)
        {
            return Err(self.retain(target, stale()));
        }
        let replaced = match self.restore_displaced(target, displaced) {
            Ok(name) => name,
            Err(error) => {
                #[cfg(windows)]
                self.restore_missing(target, displaced);
                return Err(self.retain(target, error));
            }
        };
        // A second editor may have replaced or edited our candidate during the restoration itself.
        if !matches_file(
            &self.stage.path().join(replaced),
            self.identity,
            self.digest,
            published_access,
            None,
        )
        .unwrap_or(false)
        {
            return Err(self.retain(target, stale()));
        }
        if let Err(error) = target.sync_parent() {
            return Err(self.retain(target, error));
        }
        Err(stale())
    }

    #[cfg(unix)]
    fn restore_displaced(
        &self,
        target: &Target<'_>,
        displaced: &'static str,
    ) -> io::Result<&'static str> {
        self.capture(target, displaced, "during-restore")
    }

    #[cfg(windows)]
    fn restore_displaced(
        &self,
        target: &Target<'_>,
        displaced: &'static str,
    ) -> io::Result<&'static str> {
        // ReplaceFileW merges streams and ACLs. Move the original object back to retain its exact metadata.
        let live = target.directory.path.join(target.name);
        let saved = "during-restore";
        move_unoccupied(&live, &self.stage.path().join(saved))?;
        move_unoccupied(&self.stage.path().join(displaced), &live)?;
        Ok(saved)
    }

    fn retain(self, target: &Target<'_>, error: io::Error) -> io::Error {
        let outer = self.stage.outer_path();
        let directory = target
            .root
            .join(target.relative_dir)
            .join(outer.file_name().unwrap_or_default());
        let recovery = std::fs::canonicalize(outer)
            .or_else(|_| std::path::absolute(&directory))
            .unwrap_or(directory);
        let sync = layout::sync_dir(self.stage.path())
            .and_then(|()| layout::sync_dir(outer))
            .and_then(|()| target.sync_parent());
        self.stage.keep();
        let detail = sync
            .err()
            .map(|e| format!("; directory flush failed: {e}"))
            .unwrap_or_default();
        io::Error::other(RecoveryRequired(format!(
            "{error}; source recovery files retained at {}{detail}",
            recovery.display()
        )))
    }

    #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
    fn capture(
        &self,
        target: &Target<'_>,
        staged: &'static str,
        _backup: &'static str,
    ) -> io::Result<&'static str> {
        use rustix::fs::{self as posix, RenameFlags};
        posix::renameat_with(
            &self.staging_dir.file,
            staged,
            &target.directory.file,
            target.name,
            RenameFlags::EXCHANGE,
        )?;
        Ok(staged)
    }

    #[cfg(all(
        unix,
        not(any(target_vendor = "apple", target_os = "linux", target_os = "android"))
    ))]
    fn capture(
        &self,
        _target: &Target<'_>,
        _staged: &'static str,
        _backup: &'static str,
    ) -> io::Result<&'static str> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "atomic file exchange is unavailable",
        ))
    }

    #[cfg(unix)]
    fn capture_error(self, _target: &Target<'_>, _backup: &str, error: io::Error) -> io::Error {
        error
    }

    #[cfg(windows)]
    fn capture(
        &self,
        target: &Target<'_>,
        staged: &'static str,
        backup: &'static str,
    ) -> io::Result<&'static str> {
        let directory = self.staging_dir.pinned_path()?;
        let script = r#"
            $ErrorActionPreference = 'Stop'
            try {
                [IO.File]::Replace($env:ARDENT_REPLACEMENT, $env:ARDENT_DESTINATION, $env:ARDENT_DISPLACED)
            } catch {
                $hr = $_.Exception.GetBaseException().HResult
                # HRESULT_FROM_WIN32 for ERROR_INVALID_FUNCTION and ERROR_NOT_SUPPORTED.
                if ($hr -eq [int]0x80070001 -or $hr -eq [int]0x80070032) { exit 50 }
                throw
            }
        "#;
        let output = crate::windows_access::powershell(script)?
            .env("ARDENT_REPLACEMENT", directory.join(staged))
            .env(
                "ARDENT_DESTINATION",
                target.directory.path.join(target.name),
            )
            .env("ARDENT_DISPLACED", directory.join(backup))
            .output()?;
        // A failed ReplaceFileW can already have moved the original into the backup.
        if output.status.code() == Some(50)
            && matches!(fs::symlink_metadata(directory.join(backup)), Err(e) if e.kind() == io::ErrorKind::NotFound)
        {
            return Err(io::Error::from(io::ErrorKind::Unsupported));
        }
        if !output.status.success() {
            return Err(io::Error::other(
                String::from_utf8_lossy(&output.stderr).trim(),
            ));
        }
        Ok(backup)
    }

    #[cfg(windows)]
    fn capture_error(self, target: &Target<'_>, backup: &str, error: io::Error) -> io::Error {
        if matches!(fs::symlink_metadata(self.stage.path().join(backup)), Err(ref e) if e.kind() == io::ErrorKind::NotFound)
        {
            return error;
        }
        self.restore_missing(target, backup);
        self.retain(target, error)
    }

    #[cfg(windows)]
    fn restore_missing(&self, target: &Target<'_>, backup: &str) {
        // ReplaceFileW can move the original to the backup and then fail to install its replacement.
        let _ = move_unoccupied(
            &self.stage.path().join(backup),
            &target.directory.path.join(target.name),
        );
    }
}

fn exchange_unavailable(error: &io::Error) -> bool {
    #[cfg(unix)]
    {
        use rustix::io::Errno;
        if matches!(
            Errno::from_io_error(error),
            Some(Errno::NOTSUP | Errno::NOSYS | Errno::INVAL)
        ) {
            return true;
        }
    }
    error.kind() == io::ErrorKind::Unsupported
}

#[cfg(windows)]
fn move_unoccupied(source: &Path, destination: &Path) -> io::Result<()> {
    let output = crate::windows_access::powershell(
        "$ErrorActionPreference = 'Stop'; [IO.File]::Move($env:ARDENT_FROM, $env:ARDENT_TO)",
    )?
    .env("ARDENT_FROM", source)
    .env("ARDENT_TO", destination)
    .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).trim(),
        ));
    }
    Ok(())
}

fn matches_file(
    path: &Path,
    expected: FileIdentity,
    digest: blake3::Hash,
    access: &Access,
    locked: Option<&File>,
) -> io::Result<bool> {
    if !path.symlink_metadata()?.is_file() {
        return Ok(false);
    }
    let file = source::open_regular(path)?;
    if FileIdentity::read(&file)? != expected
        || file.metadata()?.len() > MAX_SOURCE_BYTES as u64
        || Access::read(path, &file)? != *access
    {
        return Ok(false);
    }
    let mut reader = locked.unwrap_or(&file);
    reader.rewind()?;
    let mut hash = blake3::Hasher::new();
    hash.update_reader(reader.take(MAX_SOURCE_BYTES as u64 + 1))?;
    Ok(hash.finalize() == digest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn donors_may_have_different_creation_times_but_must_share_access() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let a = Path::new("a");
        let b = Path::new("b");
        fs::write(root.path().join(a), "one")?;
        fs::write(root.path().join(b), "two")?;
        let first = Target::open(root.path(), a, b"one")?;
        let second = Target::open(root.path(), b, b"two")?;
        assert!(first.same_access(&second)?);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = root.path().join(b);
            let mode = path.metadata()?.permissions().mode();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode ^ 0o040))?;
            assert!(!first.same_access(&Target::open(root.path(), b, b"two")?)?);
        }
        Ok(())
    }

    #[test]
    fn only_project_writers_fall_back_on_an_unsupported_exchange() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let name = Path::new("source.rs");
        let path = root.path().join(name);
        fs::write(&path, "original")?;
        for (mode, error) in [
            (Publication::SingleFile, io::ErrorKind::Unsupported),
            (
                Publication::Project(&|| Ok(())),
                io::ErrorKind::PermissionDenied,
            ),
            (Publication::Project(&|| Ok(())), io::ErrorKind::Unsupported),
        ] {
            let target = Target::open(root.path(), name, b"original")?;
            let result = target.stage(b"changed")?.publish_using(
                &target,
                b"original",
                mode,
                || Ok(()),
                |_| Err(error.into()),
            );
            if matches!(mode, Publication::Project(_)) && error == io::ErrorKind::Unsupported {
                result?;
                assert_eq!(fs::read_to_string(&path)?, "changed");
            } else {
                assert_eq!(result.map(drop).expect_err("cannot publish").kind(), error);
                assert_eq!(fs::read_to_string(&path)?, "original");
            }
        }
        Ok(())
    }

    #[test]
    fn project_fallback_rechecks_the_destination_without_repeating_authorization() -> io::Result<()>
    {
        let root = tempfile::tempdir()?;
        let name = Path::new("source.yaml");
        let path = root.path().join(name);
        let destination = root.path().join("destination.yaml");
        fs::write(&path, "original")?;
        fs::write(&destination, "arrival")?;
        let target = Target::open(root.path(), name, b"original")?;
        let mut authorized = false;
        let check = || {
            if fs::read(&destination)? != b"arrival" {
                return Err(io::Error::other("destination changed"));
            }
            Ok(())
        };
        let error = target
            .stage(b"changed")?
            .publish_using(
                &target,
                b"original",
                Publication::Project(&check),
                || {
                    assert!(!authorized);
                    authorized = true;
                    Ok(())
                },
                |_| {
                    fs::write(&destination, "edited")?;
                    Err(io::ErrorKind::Unsupported.into())
                },
            )
            .map(drop)
            .expect_err("the editor saved before the fallback");
        assert!(authorized);
        assert!(error.to_string().contains("destination changed"), "{error}");
        assert_eq!(fs::read(path)?, b"original");
        assert_eq!(fs::read(destination)?, b"edited");
        Ok(())
    }

    #[test]
    fn project_rechecks_the_source_after_each_destination_read() -> io::Result<()> {
        use std::cell::Cell;

        let root = tempfile::tempdir()?;
        let name = Path::new("source.yaml");
        let path = root.path().join(name);
        let editor = root.path().join("editor-save");
        for save_on in [1, 2] {
            fs::write(&path, "original")?;
            fs::write(&editor, "external")?;
            let target = Target::open(root.path(), name, b"original")?;
            let reads = Cell::new(0);
            let error = target
                .stage(b"changed")?
                .publish_using(
                    &target,
                    b"original",
                    Publication::Project(&|| {
                        reads.set(reads.get() + 1);
                        if reads.get() == save_on {
                            fs::rename(&editor, &path)?;
                        }
                        Ok(())
                    }),
                    || Ok(()),
                    |_| {
                        assert_eq!(save_on, 2, "the first check should stop the exchange");
                        Err(io::ErrorKind::Unsupported.into())
                    },
                )
                .map(drop)
                .expect_err("the editor saved while checking the destination");
            assert!(error.to_string().contains("changed"), "{error}");
            assert_eq!(fs::read(&path)?, b"external");
        }
        Ok(())
    }

    #[test]
    fn project_fallback_rejects_a_candidate_changed_by_failed_replacement() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let name = Path::new("source.rs");
        let path = root.path().join(name);
        fs::write(&path, "original")?;
        let target = Target::open(root.path(), name, b"original")?;
        let result = target.stage(b"changed")?.publish_using(
            &target,
            b"original",
            Publication::Project(&|| Ok(())),
            || Ok(()),
            |staged| {
                fs::write(staged.stage.path().join(CANDIDATE), b"altered")?;
                Err(io::ErrorKind::Unsupported.into())
            },
        );
        assert!(
            result
                .map(drop)
                .expect_err("changed candidate")
                .to_string()
                .contains("changed")
        );
        assert_eq!(fs::read(path)?, b"original");
        Ok(())
    }

    #[test]
    fn project_fallback_checks_the_live_file_after_exchange_fails() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let name = Path::new("source.rs");
        let path = root.path().join(name);
        fs::write(&path, "original")?;
        let target = Target::open(root.path(), name, b"original")?;
        let editor = root.path().join("editor-save");
        fs::write(&editor, "external")?;
        let error = target
            .stage(b"changed")?
            .publish_using(
                &target,
                b"original",
                Publication::Project(&|| Ok(())),
                || Ok(()),
                |_| {
                    fs::rename(editor, &path)?;
                    Err(io::ErrorKind::Unsupported.into())
                },
            )
            .map(drop)
            .expect_err("the editor replaced the target before the fallback");
        assert!(error.to_string().contains("changed"), "{error}");
        assert_eq!(fs::read_to_string(&path)?, "external");
        assert_eq!(root.path().read_dir()?.count(), 1);
        Ok(())
    }

    #[test]
    fn restores_an_external_save_between_verification_and_publication() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let name = Path::new("source.rs");
        let path = root.path().join(name);
        fs::write(&path, "original")?;
        for replacement in ["external", "original"] {
            fs::write(&path, "original")?;
            let other = root.path().join("editor-save");
            fs::write(&other, replacement)?;
            let foreign = FileIdentity::read(&File::open(&other)?)?;
            let target = Target::open(root.path(), name, b"original")?;
            let error = target
                .stage(b"ardent")?
                .publish_checked(&target, b"original", || fs::rename(&other, &path))
                .expect_err("the editor replaced the final path");
            assert!(error.to_string().contains("changed"), "{error}");
            assert!(
                error
                    .get_ref()
                    .is_none_or(|cause| !cause.is::<RecoveryRequired>())
            );
            assert!(FileIdentity::read(&File::open(&path)?)? == foreign);
            assert_eq!(fs::read_to_string(&path)?, replacement);
            assert_eq!(root.path().read_dir()?.count(), 1);
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn restores_an_external_in_place_write_during_publication() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let name = Path::new("source.rs");
        let path = root.path().join(name);
        fs::write(&path, "original")?;
        let target = Target::open(root.path(), name, b"original")?;
        assert!(
            target
                .stage(b"ardent")?
                .publish_checked(&target, b"original", || fs::write(&path, "external"))
                .is_err()
        );
        assert_eq!(fs::read_to_string(path)?, "external");
        assert_eq!(root.path().read_dir()?.count(), 1);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn restores_permissions_revoked_during_publication() -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir()?;
        let name = Path::new("source.rs");
        let path = root.path().join(name);
        fs::write(&path, "original")?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644))?;
        let target = Target::open(root.path(), name, b"original")?;
        let staged = target.stage(b"ardent")?;
        let error = staged
            .publish_checked(&target, b"original", || {
                fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
            })
            .expect_err("the editor revoked access");
        assert!(error.to_string().contains("changed"), "{error}");
        assert_eq!(path.metadata()?.permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read_to_string(path)?, "original");
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn rollback_preserves_the_external_saves_security_and_streams() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let name = Path::new("source.rs");
        let path = root.path().join(name);
        let stream = root.path().join("source.rs:notes");
        fs::write(&path, "original")?;
        fs::write(&stream, "previous notes")?;
        fs::write(root.path().join("source.rs:label"), "old label")?;
        let other = root.path().join("editor-save");
        fs::write(&other, "external")?;
        fs::write(root.path().join("editor-save:label"), "revised label")?;
        fs::write(root.path().join("editor-save:extra"), "external data")?;
        let expected = Access::read(&other, &File::open(&other)?)?;
        let target = Target::open(root.path(), name, b"original")?;
        let staged = target.stage(b"ardent")?;
        assert!(
            staged
                .publish_checked(&target, b"original", || fs::rename(&other, &path))
                .is_err()
        );
        assert_eq!(fs::read_to_string(&path)?, "external");
        assert!(Access::read(&path, &File::open(&path)?)? == expected);
        assert_eq!(
            fs::read(stream).expect_err("removed stream").kind(),
            io::ErrorKind::NotFound
        );
        Ok(())
    }

    #[test]
    fn retains_the_displaced_file_when_a_second_editor_has_saved() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let name = Path::new("source.rs");
        let path = root.path().join(name);
        fs::write(&path, "original")?;
        let target = Target::open(root.path(), name, b"original")?;
        let staged = target.stage(b"ardent")?;
        fs::write(&path, "first editor")?;
        let displaced = staged.capture(&target, CANDIDATE, "original")?;
        fs::write(&path, "second editor")?;
        let recovery = root
            .path()
            .join(staged.stage.outer_path().file_name().expect("stage name"));
        let relative = staged
            .stage
            .path()
            .strip_prefix(staged.stage.outer_path())
            .expect("inner directory");
        let retained = recovery.join(relative).join(displaced);
        let error = staged
            .restore(&target, displaced)
            .map(drop)
            .expect_err("two conflicting saves");
        assert!(
            error.to_string().contains(&*recovery.display().to_string()),
            "{error}"
        );
        assert!(
            error
                .get_ref()
                .is_some_and(|cause| cause.is::<RecoveryRequired>())
        );
        use ardent_core::properties::SaveError;
        let outcome = SaveError::from(error);
        assert!(matches!(outcome, SaveError::RecoveryRequired(_)));
        assert!(
            outcome
                .to_string()
                .contains(&*recovery.display().to_string())
        );
        assert_eq!(fs::read_to_string(path)?, "second editor");
        assert_eq!(fs::read_to_string(retained)?, "first editor");
        Ok(())
    }
}
