use std::fs::{self, Metadata, Permissions};
use std::io;
use std::os::unix::fs::{self as unix, MetadataExt, PermissionsExt};
use std::path::Path;

pub(super) fn prepare_root(path: &Path, policy: &Metadata) -> io::Result<()> {
    set_access(
        path,
        &fs::symlink_metadata(path)?,
        policy.gid(),
        0o700 | (policy.mode() & 0o2077),
    )
}

pub(super) fn prepare_package(path: &Path, policy: &Metadata) -> io::Result<()> {
    let entry = fs::symlink_metadata(path)?;
    if !entry.is_file() && !entry.is_dir() {
        return Err(io::Error::other(format!(
            "unexpected release entry: {}",
            path.display()
        )));
    }
    let mode = if entry.is_dir() || entry.mode() & 0o100 != 0 {
        0o700 | (policy.mode() & 0o55)
    } else {
        0o600 | (policy.mode() & 0o44)
    };
    set_access(path, &entry, policy.gid(), mode)?;
    if entry.is_dir() {
        for child in fs::read_dir(path)? {
            prepare_package(&child?.path(), policy)?;
        }
    }
    Ok(())
}

fn set_access(path: &Path, entry: &Metadata, group: u32, mode: u32) -> io::Result<()> {
    let group_access_differs = (mode >> 3) & 7 != mode & 7;
    if entry.gid() != group && (group_access_differs || mode & 0o2000 != 0) {
        unix::chown(path, None, Some(group))?;
    } else if entry.mode() & 0o7777 == mode {
        return Ok(());
    }
    fs::set_permissions(path, Permissions::from_mode(mode))
}
