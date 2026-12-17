use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{File, FileTimes, Metadata};
use std::io::{self, Read};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{FileTimesExt, MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::time::SystemTime;

use ardent_format::MAX_SOURCE_BYTES;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use same_file::Handle;

use crate::windows_access;

#[derive(Clone, Eq, PartialEq)]
pub(super) struct MetadataStamp {
    created: SystemTime,
    attributes: u32,
    owner: Vec<u8>,
    group: Vec<u8>,
    dacl: Vec<u8>,
    streams: BTreeMap<OsString, blake3::Hash>,
}

impl MetadataStamp {
    pub(super) fn same_access(&self, other: &Self) -> bool {
        self.owner == other.owner && self.group == other.group && self.dacl == other.dacl
    }

    pub(super) fn read(path: &Path, metadata: &Metadata) -> io::Result<Self> {
        // CopyFileEx may substitute a different encryption key or change sparse/compressed storage.
        const COPYABLE_ATTRIBUTES: u32 = 0x2 | 0x4 | 0x20 | 0x80 | 0x2000;
        let attributes = metadata.file_attributes();
        if attributes & !COPYABLE_ATTRIBUTES != 0 {
            return Err(io::Error::other(
                "cannot preserve the source file attributes",
            ));
        }
        let output = inspect_security_and_streams(path)?;
        let mut lines = output
            .trim_ascii_end()
            .split(|byte| *byte == b'\n')
            .map(|line| line.strip_suffix(b"\r").unwrap_or(line));
        let mut field = || {
            lines
                .next()
                .filter(|line| !line.is_empty())
                .map(<[u8]>::to_vec)
                .ok_or_else(|| io::Error::other("missing source security descriptor"))
        };
        let owner = field()?;
        let group = field()?;
        let dacl = field()?;
        let mut streams = BTreeMap::new();
        let mut remaining = MAX_SOURCE_BYTES as u64;
        for line in lines {
            let name = line
                .strip_prefix(b"stream ")
                .ok_or_else(|| io::Error::other("invalid stream name"))?;
            let encoded = STANDARD.decode(name).map_err(io::Error::other)?;
            let units = encoded.chunks_exact(2);
            if !units.remainder().is_empty() {
                return Err(io::Error::other("invalid stream name"));
            }
            let wide: Vec<_> = units
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            if wide.is_empty() || wide.iter().any(|unit| matches!(unit, 0 | 47 | 58 | 92)) {
                return Err(io::Error::other("invalid stream name"));
            }
            let name = OsString::from_wide(&wide);
            let mut stream = path.as_os_str().to_owned();
            stream.push(":");
            stream.push(&name);
            streams.insert(name, hash_stream(File::open(stream)?, &mut remaining)?);
        }
        Ok(Self {
            created: metadata.created()?,
            // Windows sets Archive on a write and uses Normal only in the absence of other attributes.
            attributes: attributes & !(0x20 | 0x80),
            owner,
            group,
            dacl,
            streams,
        })
    }

    pub(super) fn merged_into(mut self, replacement: &Self) -> Self {
        // ReplaceFileW retains the old creation time, DACL and streams missing from the replacement.
        self.owner.clone_from(&replacement.owner);
        self.group.clone_from(&replacement.group);
        self.attributes = replacement.attributes;
        self.streams.extend(replacement.streams.clone());
        self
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

fn inspect_security_and_streams(path: &Path) -> io::Result<Vec<u8>> {
    let script = r#"
        $ErrorActionPreference = 'Stop'
        $sections = [Security.AccessControl.AccessControlSections]'Owner,Group,Access'
        $file = [IO.FileInfo]::new($env:ARDENT_SOURCE_PATH)
        $acl = $file.GetAccessControl($sections)
        $acl.GetOwner([Security.Principal.SecurityIdentifier]).Value
        $acl.GetGroup([Security.Principal.SecurityIdentifier]).Value
        $dacl = $acl.GetSecurityDescriptorSddlForm([Security.AccessControl.AccessControlSections]::Access)
        $dacl -creplace '^D:(?:AI|AR|P)*', "$($acl.AreAccessRulesProtected):"
        $remaining = [long]$env:ARDENT_STREAM_LIMIT
        Get-Item -LiteralPath $env:ARDENT_SOURCE_PATH -Force -Stream * | ForEach-Object {
            if ($_.Stream -ne ':$DATA') {
                $remaining -= $_.Length
                if ($remaining -lt 0) {
                    throw "source named streams exceed the $($env:ARDENT_STREAM_LIMIT)-byte limit"
                }
                'stream ' + [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($_.Stream))
            }
        }
    "#;
    let output = windows_access::powershell(script)?
        .env("ARDENT_SOURCE_PATH", path)
        .env("ARDENT_STREAM_LIMIT", MAX_SOURCE_BYTES.to_string())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "cannot inspect source metadata: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(output.stdout)
}

fn hash_stream(stream: impl Read, remaining: &mut u64) -> io::Result<blake3::Hash> {
    let mut hash = blake3::Hasher::new();
    let size = io::copy(&mut stream.take(*remaining + 1), &mut hash)?;
    *remaining = remaining.checked_sub(size).ok_or_else(|| {
        io::Error::other(format!(
            "source named streams exceed the {MAX_SOURCE_BYTES}-byte limit"
        ))
    })?;
    Ok(hash.finalize())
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
    // A named stream may have grown since the revision was opened. Check again before CopyFileEx.
    inspect_security_and_streams(path)?;
    Ok(handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn rollback_expects_the_replacement_owner_and_group_and_the_displaced_dacl() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("source");
        let file = File::create(&path)?;
        let mut displaced = MetadataStamp::read(&path, &file.metadata()?)?;
        let mut replacement = displaced.clone();
        displaced.dacl = b"displaced access".to_vec();
        replacement.owner = b"replacement owner".to_vec();
        replacement.group = b"replacement group".to_vec();
        let merged = displaced.merged_into(&replacement);
        assert_eq!(merged.owner, replacement.owner);
        assert_eq!(merged.group, replacement.group);
        assert_eq!(merged.dacl, b"displaced access");
        Ok(())
    }

    #[test]
    fn stops_reading_a_growing_stream_at_the_remaining_budget() -> io::Result<()> {
        let mut remaining = 5;
        assert_eq!(
            hash_stream(&b"abc"[..], &mut remaining)?,
            blake3::hash(b"abc")
        );
        let mut growing = &b"1234"[..];
        assert!(hash_stream(&mut growing, &mut remaining).is_err());
        assert_eq!(growing, b"4");
        assert_eq!(
            hash_stream(&b"12"[..], &mut remaining)?,
            blake3::hash(b"12")
        );
        assert_eq!(remaining, 0);
        Ok(())
    }

    #[test]
    fn rejects_streams_that_exceed_the_combined_limit_before_staging() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let name = Path::new("source.rs");
        let path = directory.path().join(name);
        fs::write(&path, b"old")?;
        let target = super::super::Target::open(directory.path(), name, b"old")?;
        File::create(directory.path().join("source.rs:notes"))?.set_len(MAX_SOURCE_BYTES as u64)?;
        fs::write(directory.path().join("source.rs:more"), b"x")?;
        let Err(error) = target.stage(b"new") else {
            return Err(io::Error::other(
                "staged a source with oversized named streams",
            ));
        };
        assert!(
            error.to_string().contains("source named streams exceed"),
            "{error}"
        );
        assert_eq!(fs::read(path)?, b"old");
        assert_eq!(directory.path().read_dir()?.count(), 1);
        Ok(())
    }
}
