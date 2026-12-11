//! Translate protocol ranges against the reviewed bytes, indexing one file at a time.
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io;
use std::path::{Component, Path, PathBuf};

use super::super::{lsp_session, workspace};
use super::replies::TextEdit;
use super::{Encoding, SourceReplacement, WorkspaceSnapshot, error};
use crate::tracked;
use lsp_session::IndexedText;

pub(super) struct ReplyRanges {
    root: PathBuf,
    encoding: Encoding,
}

impl ReplyRanges {
    pub(super) fn new(root: &Path, encoding: Encoding) -> io::Result<Self> {
        // Use the same local drive representation as incoming file URIs on Windows.
        let root = lsp_session::uri_path(&lsp_session::file_uri(root)?)?;
        Ok(Self { root, encoding })
    }

    pub(super) fn file(&self, uri: &str) -> io::Result<String> {
        let path = lsp_session::uri_path(uri)?;
        let outside = || {
            error(format!(
                "{} is outside the project write policy",
                path.display()
            ))
        };
        let relative = path.strip_prefix(&self.root).map_err(|_| outside())?;
        if relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(outside());
        }
        tracked::source_path(relative).ok_or_else(|| error("Invalid file path"))
    }

    pub(super) fn uri(&self, file: &str) -> io::Result<String> {
        lsp_session::file_uri(&self.root.join(file))
    }

    pub(super) fn one(
        &self,
        snapshot: &WorkspaceSnapshot,
        edit: TextEdit<'_>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<SourceReplacement> {
        workspace::check_active(active)?;
        let file = self.file(edit.uri)?;
        let bytes = snapshot.source(&file)?;
        let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
        self.replacement(&file, &IndexedText::new(text), edit)
    }

    pub(super) fn resolve<'a, 'b>(
        &self,
        edits: impl Iterator<Item = io::Result<TextEdit<'a>>>,
        read: impl FnMut(&str) -> io::Result<Cow<'b, [u8]>>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<SourceReplacement>> {
        self.resolve_with(edits, read, active, |_, _| Ok(()))
    }

    pub(super) fn resolve_with<'a, 'b>(
        &self,
        edits: impl Iterator<Item = io::Result<TextEdit<'a>>>,
        mut read: impl FnMut(&str) -> io::Result<Cow<'b, [u8]>>,
        active: &dyn Fn() -> bool,
        mut adjust: impl FnMut(&str, &mut [SourceReplacement]) -> io::Result<()>,
    ) -> io::Result<Vec<SourceReplacement>> {
        let mut files = BTreeMap::<String, Vec<TextEdit>>::new();
        for edit in edits {
            workspace::check_active(active)?;
            let edit = edit?;
            files.entry(self.file(edit.uri)?).or_default().push(edit);
        }

        let mut replacements = Vec::new();
        for (file, edits) in files {
            workspace::check_active(active)?;
            let bytes = read(&file)?;
            let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
            let indexed = IndexedText::new(text);
            let start = replacements.len();
            for edit in edits {
                workspace::check_active(active)?;
                replacements.push(self.replacement(&file, &indexed, edit)?);
            }
            adjust(text, &mut replacements[start..])?;
        }
        Ok(replacements)
    }

    fn replacement(
        &self,
        file: &str,
        indexed: &IndexedText<'_>,
        edit: TextEdit<'_>,
    ) -> io::Result<SourceReplacement> {
        let start = indexed.byte(self.encoding, &edit.range["start"])?;
        let end = indexed.byte(self.encoding, &edit.range["end"])?;
        let range = start..end;
        let old = indexed
            .slice(range.clone())
            .ok_or_else(|| error(format!("Invalid range in {file}")))?;
        Ok(SourceReplacement {
            file: file.into(),
            range,
            old: old.into(),
            new: edit.new_text.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use serde_json::json;

    use super::*;

    #[test]
    fn interleaved_locations_read_each_verified_file_once_and_honor_cancellation() -> io::Result<()>
    {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let uri_a = lsp_session::file_uri(&root.join("a.rs"))?;
        let uri_b = lsp_session::file_uri(&root.join("b.rs"))?;
        let ranges = ReplyRanges::new(root, Encoding::Utf16)?;
        let span = json!({"start":{"line":1,"character":2},"end":{"line":1,"character":7}});
        let edits = || {
            [&uri_a, &uri_b, &uri_a].into_iter().map(|uri| {
                Ok(TextEdit {
                    uri,
                    range: &span,
                    new_text: "restart",
                })
            })
        };
        let source = "head\r\n🌳reset\r".as_bytes();
        let mut reads = Vec::new();
        let replacements = ranges.resolve(
            edits(),
            |file| {
                reads.push(file.to_owned());
                Ok(Cow::Borrowed(source))
            },
            &|| true,
        )?;
        assert_eq!(reads, ["a.rs", "b.rs"]);
        assert_eq!(replacements.len(), 3);
        assert!(
            replacements
                .iter()
                .all(|edit| edit.old == "reset" && edit.range == (10..15))
        );

        let after_read = Cell::new(None::<usize>);
        let result = ranges.resolve(
            edits(),
            |_| {
                assert!(
                    after_read.replace(Some(0)).is_none(),
                    "read another file after cancellation"
                );
                Ok(Cow::Borrowed(source))
            },
            &|| match after_read.get() {
                None => true,
                Some(n) => {
                    after_read.set(Some(n + 1));
                    n == 0
                }
            },
        );
        assert!(result.is_err_and(|e| e.kind() == io::ErrorKind::Interrupted));
        Ok(())
    }
}
