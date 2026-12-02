use std::fs::{File, FileTimes, Metadata};
use std::io;
use std::os::windows::fs::{FileTimesExt, MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::time::SystemTime;

use same_file::Handle;

use crate::windows_access;

#[derive(Eq, PartialEq)]
pub(super) struct MetadataStamp {
    created: SystemTime,
    attributes: u32,
    security: Vec<u8>,
}

impl MetadataStamp {
    pub(super) fn read(path: &Path, metadata: &Metadata) -> io::Result<Self> {
        // CopyFileEx may substitute a different encryption key or change sparse/compressed storage.
        const COPYABLE_ATTRIBUTES: u32 = 0x2 | 0x4 | 0x20 | 0x80 | 0x2000;
        let attributes = metadata.file_attributes();
        if attributes & !COPYABLE_ATTRIBUTES != 0 {
            return Err(io::Error::other(
                "cannot preserve the source file attributes",
            ));
        }
        let script = r#"
            $ErrorActionPreference = 'Stop'
            $sections = [Security.AccessControl.AccessControlSections]'Owner,Group,Access'
            $file = [IO.FileInfo]::new($env:ARDENT_SOURCE_PATH)
            $acl = $file.GetAccessControl($sections)
            $acl.GetOwner([Security.Principal.SecurityIdentifier]).Value
            $acl.GetGroup([Security.Principal.SecurityIdentifier]).Value
            $dacl = $acl.GetSecurityDescriptorSddlForm([Security.AccessControl.AccessControlSections]::Access)
            $dacl -creplace '^D:(?:AI|AR|P)*', "$($acl.AreAccessRulesProtected):"
        "#;
        let output = windows_access::powershell(script)?
            .env("ARDENT_SOURCE_PATH", path)
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "cannot inspect source security: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        Ok(Self {
            created: metadata.created()?,
            // Windows sets Archive on a write and uses Normal only in the absence of other attributes.
            attributes: attributes & !(0x20 | 0x80),
            security: output.stdout,
        })
    }

    pub(super) fn verify_copy(&self, path: &Path, file: &File) -> io::Result<()> {
        file.set_times(FileTimes::new().set_created(self.created))?;
        if Self::read(path, &file.metadata()?)? != *self {
            return Err(io::Error::other(
                "could not preserve source ownership, access or attributes",
            ));
        }
        Ok(())
    }
}

// Keep path-based metadata and stream copies on the originally opened file until the final rename.
pub(super) fn pin_source(path: &Path, expected: &Handle) -> io::Result<Handle> {
    let pin = File::options()
        .access_mode(0)
        .share_mode(0x3)
        .custom_flags(0x00200000)
        .open(path)?;
    let handle = Handle::from_file(pin)?;
    if &handle != expected {
        return Err(super::stale());
    }
    Ok(handle)
}
