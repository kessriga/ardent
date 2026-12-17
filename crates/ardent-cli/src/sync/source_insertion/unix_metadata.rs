//! Copy source metadata through the open files, verifying what the filesystem actually retained.
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::unix::ffi::OsStrExt;

use rustix::fs::{self, XattrFlags};
use rustix::io::Errno;

#[cfg(target_os = "macos")]
pub(super) fn inode_path(metadata: &std::fs::Metadata) -> std::path::PathBuf {
    use std::os::unix::fs::MetadataExt;
    // volfs resolves a path against the inode pinned by the file or directory handle.
    std::path::Path::new("/.vol")
        .join(metadata.dev().to_string())
        .join(metadata.ino().to_string())
}

#[cfg(target_os = "macos")]
pub(super) fn mode_overridden_by_acl(metadata: &std::fs::Metadata) -> io::Result<bool> {
    use exacl::{AclEntryKind, Flag, Perm};
    use rustix::process;

    // A successful RDWR open already checked the effective ACL for an unprivileged user.
    if !process::geteuid().is_root() {
        return Ok(true);
    }
    // Root bypasses the kernel permission check. Respect the first applicable write ACE.
    for entry in exacl::getfacl(inode_path(metadata), None)? {
        if entry.flags.contains(Flag::ONLY_INHERIT) || !entry.perms.contains(Perm::WRITE) {
            continue;
        }
        let applies = match entry.kind {
            AclEntryKind::User => entry.name == "root",
            AclEntryKind::Group => root_in_group(&entry.name)?,
            _ => return Ok(false),
        };
        if applies {
            return Ok(entry.allow);
        }
    }
    Ok(false)
}

#[cfg(target_os = "macos")]
fn root_in_group(group: &str) -> io::Result<bool> {
    // Directory Services resolves nested and network groups as well as local groups.
    let result = std::process::Command::new("/usr/bin/dsmemberutil")
        .args(["checkmembership", "-u", "0", "-G", group])
        .env("LC_ALL", "C")
        .output()?;
    match (result.status.success(), result.stdout.as_slice()) {
        (true, b"user is a member of the group\n") => Ok(true),
        (true, b"user is not a member of the group\n") => Ok(false),
        _ => Err(io::Error::other(
            "could not resolve group membership for source ACL",
        )),
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct Stamp {
    attributes: BTreeMap<OsString, blake3::Hash>,
    #[cfg(target_os = "macos")]
    flags: u32,
    #[cfg(target_os = "macos")]
    acl: Vec<exacl::AclEntry>,
    #[cfg(target_os = "macos")]
    created: std::time::SystemTime,
    #[cfg(any(target_os = "linux", target_os = "android"))]
    flags: Option<fs::IFlags>,
}

impl Stamp {
    pub(super) fn read(file: &File) -> io::Result<Self> {
        let mut attributes = BTreeMap::new();
        for name in names(file)? {
            let hash = blake3::hash(&attribute(file, &name)?);
            attributes.insert(name, hash);
        }
        #[cfg(target_os = "macos")]
        {
            use std::os::macos::fs::MetadataExt;
            let metadata = file.metadata()?;
            Ok(Self {
                attributes,
                flags: metadata.st_flags(),
                acl: exacl::getfacl(inode_path(&metadata), None)?,
                created: metadata.created()?,
            })
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            Ok(Self {
                attributes,
                flags: inode_flags(file)?,
            })
        }
    }
}

pub(super) fn preserve(original: &File, staged: &File) -> io::Result<()> {
    let source_names = names(original)?;
    let staged_names = names(staged)?;
    if !staged_names.is_subset(&source_names) {
        return Err(io::Error::other(
            "staged file inherited different extended attributes",
        ));
    }
    for name in &source_names {
        // Signatures describe the old content. File capabilities must not be transferred to edited code.
        if matches!(
            name.as_bytes(),
            b"security.capability" | b"security.ima" | b"security.evm"
        ) || name.as_bytes().starts_with(b"com.apple.cs.")
        {
            return Err(io::Error::other(
                "cannot replace a source with content-bound security attributes",
            ));
        }
        let value = attribute(original, name)?;
        if staged_names.contains(name) && attribute(staged, name)? == value {
            continue;
        }
        fs::fsetxattr(staged, name, &value, XattrFlags::empty())?;
        if attribute(staged, name)? != value {
            return Err(io::Error::other(
                "could not preserve source extended attribute",
            ));
        }
    }
    if names(staged)? != source_names {
        return Err(io::Error::other(
            "could not preserve source extended attributes",
        ));
    }
    verify_flags(original, staged)?;
    #[cfg(target_os = "macos")]
    {
        use std::fs::FileTimes;
        use std::os::macos::fs::FileTimesExt;
        staged.set_times(FileTimes::new().set_created(original.metadata()?.created()?))?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn verify_flags(original: &File, staged: &File) -> io::Result<()> {
    use std::os::macos::fs::MetadataExt;
    if original.metadata()?.st_flags() != staged.metadata()?.st_flags() {
        return Err(io::Error::other("cannot preserve the source file flags"));
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn verify_flags(original: &File, staged: &File) -> io::Result<()> {
    if inode_flags(original)? != inode_flags(staged)? {
        return Err(io::Error::other("cannot preserve the source inode flags"));
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn inode_flags(file: &File) -> io::Result<Option<fs::IFlags>> {
    match fs::ioctl_getflags(file) {
        Ok(flags) => Ok(Some(flags)),
        Err(Errno::NOTTY | Errno::NOTSUP) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub(super) fn access_acl(file: &File) -> io::Result<Option<Vec<u8>>> {
    let name = OsStr::new("system.posix_acl_access");
    names(file)?
        .contains(name)
        .then(|| attribute(file, name))
        .transpose()
}

fn names(file: &File) -> io::Result<BTreeSet<OsString>> {
    let size = match fs::flistxattr_query(file) {
        Ok(size) => size,
        Err(Errno::NOTSUP) => return Ok(BTreeSet::new()),
        Err(err) => return Err(err.into()),
    };
    let list = read_buffer(size, |buffer| fs::flistxattr(file, buffer))?;
    Ok(list
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .map(|name| OsStr::from_bytes(name).to_owned())
        .collect())
}

fn attribute(file: &File, name: &OsStr) -> io::Result<Vec<u8>> {
    read_buffer(fs::fgetxattr_query(file, name)?, |buffer| {
        fs::fgetxattr(file, name, buffer)
    })
}

fn read_buffer(
    size: usize,
    read: impl FnOnce(&mut [u8]) -> rustix::io::Result<usize>,
) -> io::Result<Vec<u8>> {
    // A macOS resource fork can be arbitrarily large. Refuse it before allocating.
    const MAX_ATTRIBUTE_BYTES: usize = 16 * 1024 * 1024;
    if size > MAX_ATTRIBUTE_BYTES {
        return Err(io::Error::other(
            "source extended attribute exceeds the 16 MiB copy limit",
        ));
    }
    // A zero-size syscall buffer queries the length again instead of reading the attribute.
    let mut buffer = vec![0; size.max(1)];
    if read(&mut buffer)? != size {
        return Err(super::stale());
    }
    buffer.truncate(size);
    Ok(buffer)
}
