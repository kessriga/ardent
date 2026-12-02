use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use ardent_core::config::ConfigScope;
use ardent_format::{MAX_SOURCE_BYTES, patterns};

use super::{Project, settings, source, source_insertion};
use crate::{tracked, xdg};

impl Project {
    pub(crate) fn readable_files(&self) -> io::Result<Vec<String>> {
        self.readable_paths(None)
    }

    fn readable_paths(&self, scope: Option<&str>) -> io::Result<Vec<String>> {
        let config = settings::load(
            &self.root,
            xdg::config_dir().as_deref(),
            ConfigScope::browse_settings,
        )
        .map_err(|error| io::Error::other(error.to_string()))?;
        let exclude = patterns::compile(&self.root, config.exclude.as_deref().unwrap_or_default())
            .map_err(io::Error::other)?;
        tracked::project_files(&self.root, exclude, scope)
    }

    fn open_readable(&self, path: &str) -> io::Result<File> {
        if self
            .readable_paths(Some(path))?
            .binary_search_by(|name| name.as_str().cmp(path))
            .is_err()
        {
            return Err(io::Error::other(
                "file is outside the project's readable sources",
            ));
        }
        source_insertion::open_project_file(&self.root, Path::new(path))
    }

    pub(crate) fn outline_source(&self, path: &str) -> io::Result<Vec<u8>> {
        let file = self.open_readable(path)?;
        let size = file.metadata()?.len();
        source::read(file, size, MAX_SOURCE_BYTES)
    }

    pub(crate) fn read_source_page(&self, path: &str, offset: u64) -> io::Result<SourcePage> {
        read_page(self.open_readable(path)?, offset)
    }
}

pub(crate) struct SourcePage {
    pub text: String,
    pub revision: String,
    pub next: Option<u64>,
}

// Hash the same bytes from which we return the page so pages can be joined across requests.
fn read_page(mut file: impl Read, offset: u64) -> io::Result<SourcePage> {
    const PAGE: u64 = 32 * 1024;
    let mut buffer = [0; 8192];
    let mut start = 0u64;
    let mut hash = blake3::Hasher::new();
    let mut bytes = Vec::new();
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        let first = offset.saturating_sub(start).min(n as u64) as usize;
        let last = offset
            .saturating_add(PAGE)
            .saturating_sub(start)
            .min(n as u64) as usize;
        bytes.extend_from_slice(&buffer[first..last]);
        start += n as u64;
    }
    if offset > start {
        return Err(io::Error::other(
            "offset is beyond the end of the source file",
        ));
    }
    if let Err(error) = std::str::from_utf8(&bytes) {
        if error.error_len().is_some() || offset + bytes.len() as u64 == start {
            return Err(io::Error::other(
                "expected UTF-8 project source at a character boundary",
            ));
        }
        bytes.truncate(error.valid_up_to());
    }
    let end = offset + bytes.len() as u64;
    Ok(SourcePage {
        text: String::from_utf8(bytes).map_err(io::Error::other)?,
        revision: hash.finalize().to_hex().to_string(),
        next: (end < start).then_some(end),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_empty_pages_and_rejects_non_character_offsets_and_malformed_source() -> io::Result<()>
    {
        let text = "é".as_bytes();
        let page = read_page(text, 2)?;
        assert!(page.text.is_empty() && page.next.is_none());
        assert_eq!(page.revision, ardent_core::structure::content_hash(text));
        assert!(read_page(text, 1).is_err());
        assert!(read_page(text, u64::MAX).is_err());
        assert!(read_page(&[0xe2, 0x82][..], 0).is_err());
        Ok(())
    }
    #[test]
    fn reconstructs_utf8_across_page_boundaries() -> io::Result<()> {
        let text = "a".repeat(32 * 1024 - 1) + "田z";
        let first = read_page(text.as_bytes(), 0)?;
        let second = read_page(
            text.as_bytes(),
            first
                .next
                .ok_or_else(|| io::Error::other("expected second page"))?,
        )?;
        assert_eq!(first.revision, second.revision);
        assert_eq!(first.text + &second.text, text);
        assert!(second.next.is_none());
        Ok(())
    }
}
