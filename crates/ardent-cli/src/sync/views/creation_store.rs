//! Prepare the new nodes' authored fields without publishing either half of a creation.
use std::collections::HashSet;
use std::io;
use std::path::Path;

use ardent_core::view::{ViewEntry, ViewFile};
use ardent_format::MAX_SOURCE_BYTES;

use super::identity::{ReviewedCandidate, ReviewedReferences};
use super::{files, parse, read_regular, view_path};

mod proposal;
mod receipt;
pub(in crate::sync) use proposal::{PreparedCreation, ProposedCreation};
pub(super) use receipt::cancel_unpublished;
pub(crate) use receipt::{recover, require_settled};

#[derive(Debug)]
pub(crate) struct StoredInitialization {
    before: Option<String>,
    draft: ViewFile,
    first_addition: usize,
}

impl StoredInitialization {
    pub(super) fn new(
        before: Option<String>,
        mut draft: ViewFile,
        additions: Vec<ViewEntry>,
    ) -> io::Result<Self> {
        let first_addition = draft.entries.len();
        draft.entries.extend(additions);
        files::serialize(&draft, MAX_SOURCE_BYTES)?;
        Ok(Self {
            before,
            draft,
            first_addition,
        })
    }

    fn additions(&self) -> &[ViewEntry] {
        &self.draft.entries[self.first_addition..]
    }

    pub(crate) fn into_view(self) -> ViewFile {
        self.draft
    }

    pub(in crate::sync) fn review_notes(&self) -> io::Result<Vec<String>> {
        let mut notes = Vec::new();
        for entry in self.additions() {
            let path = &entry.anchor.link.path;
            for (key, value) in &entry.fields {
                let value = serde_json::to_string(value)?;
                notes.push(format!("store {key} = {value} on {path:?}"));
            }
        }
        Ok(notes)
    }

    pub(in crate::sync) fn stage(
        &self,
        root: &Path,
        file: &str,
        source: &[u8],
        candidate: &[u8],
        reorder: Option<&super::reorder::Receipt>,
    ) -> io::Result<receipt::Receipt> {
        receipt::Receipt::stage(root, file, source, candidate, self, reorder)
    }
}

fn optional_bytes(dir: &Path, path: &Path) -> io::Result<Option<Vec<u8>>> {
    match read_regular(dir, path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn used_ids(dir: &Path, destination: &Path) -> io::Result<HashSet<String>> {
    let mut errors = Vec::new();
    let (all, unreadable) = files::discover(dir, Default::default(), &mut errors)?;
    if super::blocked(dir, destination, &unreadable) {
        return Err(io::Error::other(format!(
            "Cannot read the destination tag view: {}",
            errors.join(", ")
        )));
    }
    Ok(all
        .into_values()
        .flat_map(|file| file.view.entries.into_iter().filter_map(|entry| entry.id))
        .collect())
}
