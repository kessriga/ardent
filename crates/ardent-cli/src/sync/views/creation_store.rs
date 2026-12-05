//! Prepare the new nodes' authored fields without publishing either half of a creation.
use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::Path;

use ardent_core::outline::Outline;
use ardent_core::structure;
use ardent_core::tags::TAG_VIEW;
use ardent_core::view::{Anchor, AnchorIndex, FieldValue, Fields, ViewEntry, ViewFile};
use ardent_format::MAX_SOURCE_BYTES;

use super::{ActionTags, files, parse, read_regular, view_path};

mod receipt;
pub(crate) use receipt::{recover, require_settled};

#[derive(Debug)]
pub(crate) struct StoredInitialization {
    before: Option<String>,
    draft: ViewFile,
    bytes: Vec<u8>,
    additions: Vec<ViewEntry>,
    digest: String,
}

impl StoredInitialization {
    pub(crate) fn view(&self) -> &ViewFile {
        &self.draft
    }

    pub(crate) fn candidate_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn digest(&self) -> &str {
        &self.digest
    }

    pub(crate) fn stage(
        &self,
        root: &Path,
        file: &str,
        source: &[u8],
        candidate: &[u8],
    ) -> io::Result<receipt::Receipt> {
        receipt::Receipt::stage(root, file, source, candidate, self)
    }
}

fn optional_bytes(dir: &Path, path: &Path) -> io::Result<Option<Vec<u8>>> {
    match read_regular(dir, path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

// Entry IDs and timestamps are allocated at publication. An earlier step in a plan can
// have produced this view, so compare the values and anchors that readers actually approved.
fn content_digest(view: &ViewFile) -> io::Result<String> {
    let mut view = view.clone();
    for entry in &mut view.entries {
        entry.id = None;
        entry.created = None;
    }
    view.entries
        .sort_by(|a, b| a.anchor.link.path.cmp(&b.anchor.link.path));
    let bytes = serde_json::to_vec(&view)?;
    Ok(structure::content_hash(&bytes))
}

pub(in crate::sync) fn prepare(
    tags: &ActionTags,
    file: &str,
    outline: &Outline,
    values: Vec<(String, String, FieldValue)>,
    previous: Option<&[u8]>,
) -> io::Result<StoredInitialization> {
    let local = view_path(file, TAG_VIEW);
    let disk;
    let raw = match previous {
        Some(bytes) => Some(bytes),
        None => {
            disk = optional_bytes(&tags.dir, &local)?;
            disk.as_deref()
        }
    };
    let mut draft = raw.map(parse).transpose()?.unwrap_or_default();
    if previous.is_none() && tags.files.get(&local).map(|f| &f.view) != raw.map(|_| &draft) {
        return Err(io::Error::other("The tag view changed during preview"));
    }
    let before = raw.map(structure::content_hash);
    let mut fields_by_node = BTreeMap::<String, Fields>::new();
    for (path, key, value) in values {
        if fields_by_node
            .entry(path)
            .or_default()
            .insert(key, value)
            .is_some()
        {
            return Err(io::Error::other("Duplicate stored initialization"));
        }
    }
    let index = AnchorIndex::new([(file, outline)]);
    let mut additions = Vec::new();
    for (path, fields) in fields_by_node {
        let node = outline
            .nodes
            .iter()
            .find(|node| node.path == path)
            .ok_or_else(|| io::Error::other("Missing prospective stored property owner"))?;
        // A stale anchor can resolve to a newly inserted node. Do not adopt or overwrite it.
        let conflicts = draft.entries.iter().any(|entry| {
            let mut link = entry.anchor.link.clone();
            link.path == path || index.resolve(&mut link).is_some() && link.path == path
        }) || tags
            .files
            .iter()
            .filter(|(p, _)| **p != local)
            .any(|(_, f)| f.view.entries.iter().any(|e| e.anchor.link.path == path))
            || tags.conflicts.contains(&path);
        if conflicts {
            return Err(io::Error::other(format!(
                "A tag entry already targets {path}; resolve it before creating this node"
            )));
        }
        additions.push(ViewEntry {
            id: None,
            created: None,
            anchor: Anchor::for_node(node),
            fields,
            disabled_action_candidates: Default::default(),
            refs: Vec::new(),
        });
    }
    let original = content_digest(&draft)?;
    draft.entries.extend(additions.iter().cloned());
    let digest = format!("{original}:{}", content_digest(&draft)?);
    let bytes = files::serialize(&draft, MAX_SOURCE_BYTES)?.into_bytes();
    Ok(StoredInitialization {
        before,
        draft,
        bytes,
        additions,
        digest,
    })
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
