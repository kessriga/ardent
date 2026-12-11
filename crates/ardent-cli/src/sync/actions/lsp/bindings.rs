//! Re-resolve the parameter on the proposed source to detect references that change bindings.
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::ops::Range;

use serde_json::json;

use super::super::lsp_session::IndexedText;
use super::ranges::ReplyRanges;
use super::{Documents, Rename, SourceReplacement, WorkspaceSnapshot, error};

struct Projection {
    text: String,
    references: BTreeSet<(usize, usize)>,
    declaration: Option<usize>,
}

impl Projection {
    fn build(
        original: &str,
        mut edits: Vec<&SourceReplacement>,
        declaration: Option<&Range<usize>>,
        name: &str,
    ) -> io::Result<Self> {
        edits.sort_by_key(|e| (e.range.start, e.range.end));
        edits.dedup_by(|a, b| a.range == b.range && a.old == b.old && a.new == b.new);
        let mut text = String::new();
        let mut references = BTreeSet::new();
        let mut position = None;
        let mut consumed = 0;
        for edit in edits {
            let prefix = original
                .get(consumed..edit.range.start)
                .ok_or_else(|| error("Overlapping parameter rename ranges"))?;
            if original.get(edit.range.clone()) != Some(edit.old.as_str()) {
                return Err(error("Parameter rename source changed"));
            }
            push_source(&mut text, prefix)?;
            push_source(&mut text, &edit.new)?;
            // A plain edit writes the binding; expanding a shorthand appends it after ': '.
            // Contracting 'field: binding' erases the suffix and retains 'field' at the same end.
            let start = text
                .strip_suffix(name)
                .or_else(|| {
                    name.strip_prefix("r#")
                        .and_then(|bare| text.strip_suffix(bare))
                })
                .ok_or_else(|| error("Cannot locate the renamed parameter reference"))?
                .len();
            references.insert((start, text.len()));
            if declaration == Some(&edit.range) {
                position = Some(start);
            }
            consumed = edit.range.end;
        }
        push_source(&mut text, &original[consumed..])?;
        Ok(Self {
            text,
            references,
            declaration: position,
        })
    }
}

fn push_source(text: &mut String, addition: &str) -> io::Result<()> {
    if text.len().saturating_add(addition.len()) > ardent_format::MAX_SOURCE_BYTES {
        return Err(error("Edited source exceeds the format size limit"));
    }
    text.push_str(addition);
    Ok(())
}

impl Rename {
    pub(super) fn check_parameter(
        &self,
        docs: &mut Documents,
        snapshot: &WorkspaceSnapshot,
        name: &str,
        edits: &[SourceReplacement],
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let local = edits
            .iter()
            .filter(|edit| edit.file == self.file)
            .map(|edit| u32::try_from(edit.range.start).map_err(io::Error::other))
            .collect::<io::Result<Vec<_>>>()?;
        self.plugin
            .clone()
            .check_rename_binding(
                &snapshot.source(&self.file)?,
                self.identifier.start,
                name,
                &local,
            )
            .map_err(io::Error::other)?;
        let mut per_file = BTreeMap::<&str, Vec<_>>::new();
        for edit in edits {
            per_file.entry(&edit.file).or_default().push(edit);
        }
        let mut projections = BTreeMap::new();
        for (file, edits) in per_file {
            let bytes = snapshot.source(file)?;
            let original = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
            let projection = Projection::build(
                original,
                edits,
                (file == self.file).then_some(&self.identifier),
                name,
            )?;
            projections.insert(file, projection);
        }
        let result = self.projected_references(docs, &projections, active);
        // The provider's following rename request must run against the original documents.
        for file in projections.keys() {
            let bytes = snapshot.source(file)?;
            let original = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
            docs.sync(
                &self.server.uri(file)?,
                &self.server.language,
                original,
                active,
            )?;
        }
        result
    }

    fn projected_references(
        &self,
        docs: &mut Documents,
        projections: &BTreeMap<&str, Projection>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        for (file, projected) in projections {
            docs.sync_overlay(
                &self.server.uri(file)?,
                &self.server.language,
                &projected.text,
                active,
            )?;
        }
        let selected = projections
            .get(self.file.as_str())
            .ok_or_else(|| error("Missing renamed parameter"))?;
        let declaration = selected
            .declaration
            .ok_or_else(|| error("Missing renamed parameter range"))?;
        let position = docs
            .session
            .encoding
            .position(&selected.text, declaration)?;
        let reply = docs.session.request("textDocument/references", json!({
            "textDocument":{"uri":self.server.uri(&self.file)?}, "position":position, "context":{"includeDeclaration":true}
        }), active)?;
        let changed = || {
            error("Renaming this parameter would change which binding its references resolve to")
        };
        let ranges = ReplyRanges::new(&self.server.root, docs.session.encoding)?;
        let mut expected = BTreeSet::new();
        let mut texts = BTreeMap::new();
        for (&file, projected) in projections {
            expected.extend(
                projected
                    .references
                    .iter()
                    .map(|&(start, end)| (file, start, end)),
            );
            texts.insert(file, IndexedText::new(&projected.text));
        }
        let mut actual = BTreeSet::new();
        for location in reply.as_array().ok_or_else(changed)? {
            let file = ranges.file(location["uri"].as_str().ok_or_else(changed)?)?;
            let (&file, text) = texts.get_key_value(file.as_str()).ok_or_else(changed)?;
            let range = &location["range"];
            actual.insert((
                file,
                text.byte(docs.session.encoding, &range["start"])?,
                text.byte(docs.session.encoding, &range["end"])?,
            ));
        }
        if actual != expected {
            return Err(changed());
        }
        Ok(())
    }
}
