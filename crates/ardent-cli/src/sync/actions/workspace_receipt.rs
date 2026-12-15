//! Pair the project journal with a one-use approval held outside the project.
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use ardent_core::yaml::StringQuoting;
use ardent_core::{layout, yaml};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::{WorkspaceRequest, workspace_publish::Progress};
use crate::staging::Stage;
use crate::sync::{
    source,
    source_insertion::{self, Directory},
};

mod exclusion;

const RECORD: &str = ".pending-workspace-edit.yaml";
const MAX_RECEIPT_BYTES: usize = 256 << 20;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record<T> {
    schema: u32,
    request: T,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Preparing,
    Active,
    Settled,
}

struct Witness {
    phase: Phase,
    digest: blake3::Hash,
    progress: Progress,
}

impl Witness {
    fn encode(&self) -> io::Result<String> {
        let phase = match self.phase {
            Phase::Preparing => "preparing",
            Phase::Active => "active",
            Phase::Settled => "settled",
        };
        Ok(format!(
            "{phase} {} {}",
            self.digest,
            serde_json::to_string(&self.progress)?
        ))
    }

    fn decode(bytes: &[u8]) -> io::Result<Self> {
        let (phase, digest) = std::str::from_utf8(bytes)
            .ok()
            .and_then(|s| s.split_once(' '))
            .ok_or_else(unverified)?;
        let phase = match phase {
            "preparing" => Phase::Preparing,
            "active" => Phase::Active,
            "settled" => Phase::Settled,
            _ => return Err(unverified()),
        };
        let (digest, progress) = match digest.split_once(' ') {
            Some((digest, progress)) => (
                digest,
                serde_json::from_str(progress).map_err(|_| unverified())?,
            ),
            // Earlier approvals retained no evidence that an original had not already been published.
            None => (digest, Progress::legacy()),
        };
        Ok(Self {
            phase,
            progress,
            digest: blake3::Hash::from_hex(digest).map_err(|_| unverified())?,
        })
    }
}

pub(crate) fn require_settled(root: &Path) -> io::Result<()> {
    match fs::symlink_metadata(root.join(layout::ARDENT_DIR).join(RECORD)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if let Ok(Some(private)) = PrivateApproval::existing(root)
                && private.read()?.is_some_and(|w| w.phase == Phase::Active)
            {
                return Err(unverified());
            }
            Ok(())
        }
        Err(error) => Err(error),
        Ok(_) => Err(io::Error::other(
            "An interrupted workspace edit needs recovery. Run ardent sync.",
        )),
    }
}

pub(super) struct Approval {
    private: PrivateApproval,
    digest: blake3::Hash,
    pub(super) progress: Progress,
}

impl Approval {
    pub(super) fn checkpoint_view(&self, path: &Path) -> io::Result<()> {
        let mut witness = self.private.read()?.ok_or_else(unverified)?;
        if witness.phase != Phase::Active || witness.digest != self.digest {
            return Err(unverified());
        }
        let transfer = witness.progress.transfer.as_mut().ok_or_else(unverified)?;
        transfer.completed.insert(path.to_owned());
        self.private
            .write(Phase::Active, self.digest, &witness.progress)
    }

    pub(super) fn checkpoint(&self, progress: &Progress) -> io::Result<()> {
        let mut checkpoint = progress.clone();
        checkpoint.transfer.clone_from(&self.progress.transfer);
        self.private.write(Phase::Active, self.digest, &checkpoint)
    }
}

pub(super) fn store(root: &Path, request: &WorkspaceRequest) -> io::Result<Approval> {
    require_settled(root)?;
    let dir = Directory::open(root, Path::new(layout::ARDENT_DIR))?;
    let private = PrivateApproval::create(root)?;
    if private.read()?.is_some_and(|w| w.phase == Phase::Active) {
        return Err(unverified());
    }
    let raw_bytes = request.edit.files.values().try_fold(0usize, |total, file| {
        total
            .checked_add(file.before.len())?
            .checked_add(file.after.len())
    });
    if raw_bytes.is_none_or(|bytes| bytes > MAX_RECEIPT_BYTES) {
        return Err(too_large());
    }
    let record =
        yaml::to_string_with_quoting(&Record { schema: 1, request }, StringQuoting::Always)?;
    if record.len() > MAX_RECEIPT_BYTES {
        return Err(too_large());
    }
    // The shared YAML reader also enforces scalar, node-count and nesting budgets.
    // Reject a record the next process could not decode before granting any write.
    let _: Record<WorkspaceRequest> = yaml::read(&record, 1).map_err(io::Error::other)?;
    let digest = blake3::hash(record.as_bytes());
    let project = dir.pinned_path()?;
    layout::create_dir(&project, "cache/tmp")?;
    let staging = Directory::open(root, Path::new(".ardent/cache/tmp"))?;
    exclusion::ensure(root, &project, &staging.pinned_path()?)?;
    let stage = Stage::new(&staging.pinned_path()?)?;
    let mut pending = NamedTempFile::new_in(stage.path())?;
    #[cfg(windows)]
    crate::windows_access::protect_private_file(pending.path())?;
    verify_private_file(pending.as_file(), pending.path())?;
    pending.write_all(record.as_bytes())?;
    pending.as_file().sync_all()?;
    let mut progress = Progress::default();
    progress.transfer.clone_from(&request.transfer);
    private.write(Phase::Preparing, digest, &progress)?;
    let target = project.join(RECORD);
    let file = pending.persist_noclobber(&target).map_err(|e| e.error)?;
    verify_private_file(&file, &target)?;
    layout::sync_dir(&project)?;
    private.write(Phase::Active, digest, &progress)?;
    Ok(Approval {
        private,
        digest,
        progress,
    })
}

#[cfg(unix)]
fn verify_private_file(file: &fs::File, _path: &Path) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata()?;
    if metadata.uid() != rustix::process::geteuid().as_raw() || metadata.mode() & 0o077 != 0 {
        return Err(io::Error::other(
            "Workspace approval file must be owner-only",
        ));
    }
    #[cfg(target_os = "macos")]
    if !exacl::getfacl(_path, None)?.is_empty() {
        return Err(io::Error::other(
            "Workspace approval file has additional access rules",
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn verify_private_file(_file: &fs::File, path: &Path) -> io::Result<()> {
    crate::windows_access::verify_private_file(path)
}

pub(super) fn load(root: &Path) -> io::Result<Option<(WorkspaceRequest, Approval)>> {
    let relative = Path::new(layout::ARDENT_DIR).join(RECORD);
    let bytes = optional_read(root, &relative, MAX_RECEIPT_BYTES)?;
    let private = match PrivateApproval::existing(root) {
        Ok(private) => private,
        Err(_) if bytes.is_none() => return Ok(None),
        Err(error) => return Err(error),
    };
    let Some(private) = private else {
        return if bytes.is_some() {
            Err(unverified())
        } else {
            Ok(None)
        };
    };
    let Some(mut witness) = private.read()? else {
        return if bytes.is_some() {
            Err(unverified())
        } else {
            Ok(None)
        };
    };
    let Some(bytes) = bytes else {
        return match witness.phase {
            Phase::Active => Err(unverified()),
            // Either mint stopped before publishing the journal, or clear finished unlinking it.
            Phase::Preparing | Phase::Settled => {
                private.remove()?;
                Ok(None)
            }
        };
    };
    if blake3::hash(&bytes) != witness.digest {
        return Err(unverified());
    }
    if witness.phase == Phase::Settled {
        remove_project_record(root)?;
        private.remove()?;
        return Ok(None);
    }
    let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
    let mut record: Record<WorkspaceRequest> = yaml::read(text, 1).map_err(io::Error::other)?;
    record
        .request
        .transfer
        .clone_from(&witness.progress.transfer);
    if let Some(transfer) = &record.request.transfer
        && let Some(first) = record.request.edit.replacements.first_mut()
    {
        first.notes.clone_from(&transfer.notes);
    }
    if witness.phase == Phase::Preparing {
        private.write(Phase::Active, witness.digest, &witness.progress)?;
    }
    witness.progress.settle_capture(root, false, |p| {
        private.write(Phase::Active, witness.digest, p)
    })?;
    Ok(Some((
        record.request,
        Approval {
            private,
            digest: witness.digest,
            progress: witness.progress,
        },
    )))
}

pub(crate) fn clear(root: &Path) -> io::Result<()> {
    let Some(private) = PrivateApproval::existing(root)? else {
        return require_settled(root);
    };
    let Some(witness) = private.read()? else {
        return require_settled(root);
    };
    let relative = Path::new(layout::ARDENT_DIR).join(RECORD);
    let bytes = optional_read(root, &relative, MAX_RECEIPT_BYTES)?;
    if bytes
        .as_deref()
        .is_some_and(|bytes| blake3::hash(bytes) != witness.digest)
        || bytes.is_none() && witness.phase == Phase::Active
    {
        return Err(unverified());
    }
    consume(root, &private, witness)
}

/// Restore any privately captured source and revoke approval using only the owner's witness.
pub(crate) fn abandon(root: &Path) -> io::Result<()> {
    let _lock = crate::sync::lock(&root.join(layout::ARDENT_DIR))
        .map_err(|error| io::Error::other(error.to_string()))?;
    let private = PrivateApproval::existing(root)?.ok_or_else(unverified)?;
    let mut witness = private.read()?.ok_or_else(unverified)?;
    witness.progress.settle_capture(root, true, |p| {
        private.write(witness.phase, witness.digest, p)
    })?;
    consume(root, &private, witness)
}

fn consume(root: &Path, private: &PrivateApproval, witness: Witness) -> io::Result<()> {
    // Consume approval before unlinking the project copy so a restored copy cannot replay.
    private.write(Phase::Settled, witness.digest, &witness.progress)?;
    remove_project_record(root)?;
    private.remove()
}

fn remove_project_record(root: &Path) -> io::Result<()> {
    let dir = Directory::open(root, Path::new(layout::ARDENT_DIR))?;
    let pinned = dir.pinned_path()?;
    match fs::remove_file(pinned.join(RECORD)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        result => result?,
    }
    layout::sync_dir(&pinned)
}

fn optional_read(root: &Path, relative: &Path, limit: usize) -> io::Result<Option<Vec<u8>>> {
    match source_insertion::open_project_file(root, relative) {
        Ok(file) => Ok(Some(source::read(&file, file.metadata()?.len(), limit)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn unverified() -> io::Error {
    io::Error::other(
        "Cannot verify this user's approval of the pending workspace edit for this project",
    )
}

fn too_large() -> io::Error {
    io::Error::other("Workspace approval record exceeds 256 MiB")
}

#[cfg(not(test))]
fn data_home() -> io::Result<PathBuf> {
    crate::xdg::home("XDG_DATA_HOME", ".local/share")
        .ok_or_else(|| io::Error::other("Cannot locate per-user workspace approvals"))
}

#[cfg(test)]
fn data_home() -> io::Result<PathBuf> {
    use std::sync::LazyLock;
    static PRIVATE: LazyLock<tempfile::TempDir> =
        LazyLock::new(|| tempfile::tempdir().expect("private test data"));
    Ok(PRIVATE.path().to_owned())
}

struct PrivateApproval {
    directory: Directory,
    name: String,
}

impl PrivateApproval {
    fn existing(root: &Path) -> io::Result<Option<Self>> {
        let base = data_home()?.join("ardent/workspace-approvals");
        if !base.try_exists()? {
            return Ok(None);
        }
        let name = Self::project_key(root)?;
        match fs::symlink_metadata(base.join(&name)) {
            Ok(_) => Self::open(root, &base, name).map(Some),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn create(root: &Path) -> io::Result<Self> {
        let base = data_home()?.join("ardent/workspace-approvals");
        let project = root.canonicalize()?;
        let closest = base
            .ancestors()
            .find_map(|dir| dir.canonicalize().ok())
            .ok_or_else(unverified)?;
        if closest.starts_with(&project) {
            return Err(unverified());
        }
        let parent = base.parent().ok_or_else(unverified)?;
        create_data_parents(parent)?;
        create_private_dir(&base)?;
        Self::open(root, &base, Self::project_key(root)?)
    }

    fn open(root: &Path, base: &Path, name: String) -> io::Result<Self> {
        let project = root.canonicalize()?;
        let canonical = base.canonicalize()?;
        if canonical.starts_with(&project) {
            return Err(unverified());
        }
        let parent = base.parent().ok_or_else(unverified)?;
        #[cfg(unix)]
        verify_private_ancestors(&parent.canonicalize()?)?;
        let directory =
            Directory::open(parent, Path::new(base.file_name().ok_or_else(unverified)?))?;
        let pinned = directory.pinned_path()?;
        verify_private_dir(&pinned)?;
        Ok(Self { directory, name })
    }

    fn project_key(root: &Path) -> io::Result<String> {
        let project = root.canonicalize()?;
        let hash = blake3::hash(project.as_os_str().as_encoded_bytes());
        let id = Directory::open(&project, Path::new(""))?.file_id()?;
        let name = blake3::hash(id.revision(hash.to_hex().as_str()).as_bytes())
            .to_hex()
            .to_string();
        Ok(name)
    }

    fn read(&self) -> io::Result<Option<Witness>> {
        optional_read(
            &self.directory.pinned_path()?,
            Path::new(&self.name),
            MAX_RECEIPT_BYTES,
        )?
        .as_deref()
        .map(Witness::decode)
        .transpose()
    }

    fn write(&self, phase: Phase, digest: blake3::Hash, progress: &Progress) -> io::Result<()> {
        let path = self.directory.pinned_path()?;
        let mut file = NamedTempFile::new_in(&path)?;
        let witness = Witness {
            phase,
            digest,
            progress: progress.clone(),
        }
        .encode()?;
        if witness.len() > MAX_RECEIPT_BYTES {
            return Err(too_large());
        }
        file.write_all(witness.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(path.join(&self.name))
            .map_err(|err| err.error)?;
        layout::sync_dir(&path)
    }

    fn remove(&self) -> io::Result<()> {
        let path = self.directory.pinned_path()?;
        fs::remove_file(path.join(&self.name))?;
        layout::sync_dir(&path)
    }
}

fn create_data_parents(path: &Path) -> io::Result<()> {
    if path.try_exists()? {
        return Ok(());
    }
    let parent = path.parent().ok_or_else(unverified)?;
    create_data_parents(parent)?;
    match fs::create_dir(path) {
        Ok(()) => layout::sync_dir(parent),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(unix)]
fn create_private_dir(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => {
            #[cfg(target_os = "macos")]
            if !exacl::getfacl(path, None)?.is_empty() {
                exacl::setfacl(&[path], &[], None)?;
            }
            layout::sync_dir(path.parent().ok_or_else(unverified)?)
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(unix)]
fn verify_private_ancestors(parent: &Path) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let user = rustix::process::geteuid().as_raw();
    for ancestor in parent.ancestors() {
        let metadata = fs::metadata(ancestor)?;
        if (metadata.uid() != user && metadata.uid() != 0)
            || (metadata.mode() & 0o022 != 0 && metadata.mode() & 0o1000 == 0)
        {
            return Err(unverified());
        }
    }
    Ok(())
}

#[cfg(unix)]
fn verify_private_dir(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::metadata(path)?;
    if metadata.mode() & 0o077 != 0 || metadata.uid() != rustix::process::geteuid().as_raw() {
        return Err(unverified());
    }
    #[cfg(target_os = "macos")]
    if !exacl::getfacl(path, None)?.is_empty() {
        return Err(unverified());
    }
    Ok(())
}

#[cfg(windows)]
fn create_private_dir(path: &Path) -> io::Result<()> {
    if !path.try_exists()? {
        if let Err(error) = crate::windows_access::private_directory(path) {
            if !path.try_exists()? {
                return Err(error);
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn verify_private_dir(path: &Path) -> io::Result<()> {
    crate::windows_access::verify_private_directory(path).map(drop)
}

#[cfg(test)]
mod tests;
