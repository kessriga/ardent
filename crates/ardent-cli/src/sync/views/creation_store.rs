//! Prepare the new nodes' authored fields without publishing either half of a creation.
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::Path;

use ardent_core::outline::Outline;
use ardent_core::structure;
use ardent_core::tags::TagDefinitions;
use ardent_core::view::{Anchor, AnchorIndex, FieldValue, Fields, ViewEntry, ViewFile};
use ardent_format::MAX_SOURCE_BYTES;

use super::{ActionTags, files, parse, read_regular, view_path};

mod receipt;
pub(super) use receipt::cancel_unpublished;
pub(crate) use receipt::{recover, require_settled};

#[derive(Debug)]
pub(crate) struct StoredInitialization {
    before: Option<String>,
    draft: ViewFile,
    additions: Vec<ViewEntry>,
    digest: String,
}

impl StoredInitialization {
    pub(crate) fn candidate(&self) -> &ViewFile {
        &self.draft
    }

    pub(crate) fn into_view(self) -> ViewFile {
        self.draft
    }

    pub(crate) fn before(&self) -> Option<&str> {
        self.before.as_deref()
    }

    pub(crate) fn digest(&self) -> &str {
        &self.digest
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

/// Existing assignments must not acquire a newly created node or one of its generated descendants.
pub(in crate::sync) fn check_unassigned(
    tags: &ActionTags,
    file: &str,
    outline: &Outline,
    created: &str,
    definitions: &TagDefinitions,
) -> io::Result<()> {
    if tags.files.is_empty() && tags.conflicts.is_empty() {
        return Ok(());
    }
    let prefix = format!("{created}/");
    let (paths, fingerprints): (BTreeSet<_>, BTreeSet<_>) = outline
        .nodes
        .iter()
        .filter(|node| node.path == created || node.path.starts_with(&prefix))
        .map(|node| (node.path.as_str(), node.fingerprint.as_str()))
        .unzip();
    let conflict = |path: &str| {
        io::Error::other(format!(
            "A tag entry already targets {path}; resolve it before creating this node"
        ))
    };
    if let Some(path) = tags.conflicts.iter().find(|p| paths.contains(p.as_str())) {
        return Err(conflict(path));
    }
    if let Some(local) = tags.local_view() {
        let index = OnceCell::new();
        for entry in &local.entries {
            let link = &entry.anchor.link;
            if paths.contains(link.path.as_str()) {
                return Err(conflict(&link.path));
            }
            if fingerprints.contains(link.fingerprint.as_str()) {
                let mut link = link.clone();
                if index
                    .get_or_init(|| AnchorIndex::new([(file, outline)]))
                    .resolve(&mut link)
                    .is_some()
                    && paths.contains(link.path.as_str())
                {
                    return Err(conflict(&link.path));
                }
            }
        }
    }
    tags.check_other_files(
        |path| paths.contains(path),
        |fp| fingerprints.contains(fp),
        definitions,
    )
}

pub(in crate::sync) fn prepare(
    tags: &ActionTags,
    outline: &Outline,
    values: Vec<(String, String, FieldValue)>,
    references: Option<&super::reference_choices::CreationChoices>,
    moved: &BTreeMap<String, String>,
    definitions: &TagDefinitions,
) -> io::Result<StoredInitialization> {
    let mut draft = tags.local_view().cloned().unwrap_or_default();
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
    let mut additions = Vec::new();
    for (path, fields) in fields_by_node {
        let node = outline
            .nodes
            .iter()
            .find(|node| node.path == path)
            .ok_or_else(|| io::Error::other("Missing prospective stored property owner"))?;
        additions.push(ViewEntry {
            id: None,
            created: None,
            anchor: Anchor::for_node(node),
            fields,
            properties: Default::default(),
            owned_empty: Default::default(),
            requires: Vec::new(),
            disabled_action_candidates: Default::default(),
            refs: Vec::new(),
        });
    }
    if let Some(references) = references {
        references.capture(&mut additions, outline, moved, definitions)?;
    }
    let digest = structure::content_hash(&serde_json::to_vec(&additions)?);
    draft.remap_after_deletion(moved, None, Some(&definitions.fixed_string_fields()));
    draft.entries.extend(additions.iter().cloned());
    files::serialize(&draft, MAX_SOURCE_BYTES)?;
    Ok(StoredInitialization {
        before: tags.disk_revision.clone(),
        draft,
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
