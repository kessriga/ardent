//! A durable intent precedes source replacement. Recovery only finishes the corresponding tag view.
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Component, Path};

use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::tags::TAG_VIEW;
use ardent_core::view::{self, FieldValue, Status, ViewEntry, ViewFile};
use ardent_core::yaml;
use ardent_core::{outline, structure};
use ardent_format::MAX_SOURCE_BYTES;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::{StoredInitialization, files, optional_bytes, parse, used_ids, view_path};
use crate::staging::Stage;
use crate::sync::{actions, source, source_insertion};

const RECEIPT: &str = ".pending-create.yaml";

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Receipt {
    schema: u32,
    file: String,
    source_before: String,
    source_after: String,
    view_before: Option<String>,
    pub(in crate::sync) view_after: String,
    additions: Vec<ViewEntry>,
}

pub(crate) fn require_settled(root: &Path) -> io::Result<()> {
    match fs::symlink_metadata(root.join(ARDENT_DIR).join(RECEIPT)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(_) => Err(io::Error::other(
            "An interrupted creation needs recovery. Run ardent sync.",
        )),
    }
}

fn pending(root: &Path) -> io::Result<Option<Receipt>> {
    let dir = root.join(ARDENT_DIR);
    let Some(bytes) = optional_bytes(&dir, Path::new(RECEIPT))? else {
        return Ok(None);
    };
    let receipt: Receipt = yaml::read(std::str::from_utf8(&bytes).map_err(io::Error::other)?, 1)
        .map_err(io::Error::other)?;
    receipt.validate()?;
    Ok(Some(receipt))
}

pub(in crate::sync::views) fn cancel_unpublished(
    root: &Path,
    file: &str,
    before: &str,
    after: &str,
    intermediate: &str,
) -> io::Result<()> {
    if let Some(receipt) = pending(root)?
        && receipt.file == file
        && receipt.source_before == before
        && receipt.source_after == after
        && receipt.view_before.as_deref() == Some(intermediate)
    {
        receipt.discard(root)?;
    }
    Ok(())
}

pub(crate) fn recover(root: &Path) -> io::Result<()> {
    let dir = root.join(ARDENT_DIR);
    let Some(receipt) = pending(root)? else {
        return Ok(());
    };
    let file = source_insertion::open_project_file(root, Path::new(&receipt.file))?;
    let bytes = source::read(&file, file.metadata()?.len(), MAX_SOURCE_BYTES)?;
    let source_hash = structure::content_hash(&bytes);
    if source_hash == receipt.source_after {
        return receipt.finish(root);
    }
    if source_hash == receipt.source_before
        && receipt.current_view_hash(&dir)? == receipt.view_before
    {
        return receipt.discard(root);
    }
    Err(receipt.conflict())
}

fn check_view_access(dir: &Path, path: &Path, current: Option<&[u8]>) -> io::Result<()> {
    if let Some(bytes) = current {
        source_insertion::Target::open(dir, path, bytes).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("Cannot replace {}: {error}", dir.join(path).display()),
            )
        })?;
    }
    Ok(())
}

fn valid_creation_refs(entry: &ViewEntry) -> bool {
    if entry.refs.is_empty() {
        return true;
    }
    let mut mentioned = BTreeSet::new();
    for field in entry.fields.values() {
        let texts = match field {
            FieldValue::Text(value) => std::slice::from_ref(value),
            FieldValue::Texts(values) => values.as_slice(),
            _ => continue,
        };
        for text in texts {
            mentioned.extend(view::reference_ranges(text).map(|range| &text[range]));
        }
    }
    entry.refs.iter().all(|target| {
        target.status == Status::Confirmed
            && target.was.is_none()
            && mentioned.remove(target.path.as_str())
    })
}

impl Receipt {
    pub(super) fn stage(
        root: &Path,
        file: &str,
        source: &[u8],
        candidate: &[u8],
        stored: &StoredInitialization,
        reorder: Option<&crate::sync::views::reorder::Receipt>,
    ) -> io::Result<Self> {
        require_settled(root)?;
        let dir = root.join(ARDENT_DIR);
        let path = view_path(file, TAG_VIEW);
        let raw = optional_bytes(&dir, &path)?;
        if raw.as_deref().map(structure::content_hash) != stored.before {
            return Err(io::Error::other("The tag view changed before creation"));
        }
        let intermediate = match (reorder, raw.as_deref()) {
            (Some(receipt), Some(bytes)) => receipt.remapped_bytes(&dir, &path, bytes)?,
            _ => None,
        };
        let prior = intermediate
            .as_deref()
            .map(str::as_bytes)
            .or(raw.as_deref());
        let mut used = used_ids(&dir, &path)?;
        let timestamp = view::creation_time();
        let mut additions = stored.additions().to_vec();
        for entry in &mut additions {
            entry.id = Some(view::fresh_id(&mut used));
            entry.created = Some(timestamp.clone());
        }
        let mut receipt = Self {
            schema: 1,
            file: file.into(),
            source_before: structure::content_hash(source),
            source_after: structure::content_hash(candidate),
            view_before: prior.map(structure::content_hash),
            view_after: String::new(),
            additions,
        };
        receipt.validate()?;
        let view = receipt.updated_view(prior)?;
        let encoded = files::serialize(&view, MAX_SOURCE_BYTES)?;
        parse(encoded.as_bytes())?;
        receipt.view_after = structure::content_hash(encoded.as_bytes());
        let sidecar = files::Stored {
            digest: stored.before.clone(),
            ..Default::default()
        };
        sidecar
            .preflight_save(&dir, &path, raw.as_deref(), encoded.as_bytes())
            .map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("Cannot save {}: {error}", dir.join(&path).display()),
                )
            })?;
        let text = yaml::to_string(&receipt)?;
        if text.len() > MAX_SOURCE_BYTES {
            return Err(io::Error::other(
                "Creation recovery record exceeds the view size limit",
            ));
        }
        let private = Stage::new(&layout::create_dir(&dir, "cache/tmp")?)?;
        layout::write_atomic_checked(
            &dir,
            RECEIPT,
            text.as_bytes(),
            |_| NamedTempFile::new_in(private.path()),
            || require_settled(root),
        )?;
        Ok(receipt)
    }

    fn validate(&self) -> io::Result<()> {
        let file = Path::new(&self.file);
        if self.file.is_empty()
            || !file
                .components()
                .all(|part| matches!(part,Component::Normal(s) if s!=ARDENT_DIR && s!=".git"))
            || self.source_before == self.source_after
            || self.additions.is_empty()
        {
            return Err(io::Error::other("Invalid creation recovery record"));
        }
        let mut owners = std::collections::BTreeSet::new();
        for entry in &self.additions {
            if actions::source_file(&entry.anchor.link.path) != self.file
                || outline::parent_path(&entry.anchor.link.path).is_none()
                || entry.id.is_none()
                || entry.created.is_none()
                || !entry.properties.is_empty()
                || entry.fields.is_empty()
                || !valid_creation_refs(entry)
                || entry.anchor.has_quote()
                || !entry.disabled_action_candidates.is_empty()
                || !owners.insert(&entry.anchor.link.path)
                || entry.fields.keys().any(|key| {
                    !key.contains('.')
                        || matches!(
                            key.as_str(),
                            "system.root.name" | "system.root.tags" | "system.root.base"
                        )
                })
            {
                return Err(io::Error::other(
                    "Invalid stored fields in creation recovery record",
                ));
            }
        }
        Ok(())
    }

    fn conflict(&self) -> io::Error {
        io::Error::other(format!(
            "Cannot finish creation in {} because the source or tag view changed. Both files and {} are preserved for reconciliation.",
            self.file, RECEIPT
        ))
    }

    fn updated_view(&self, original: Option<&[u8]>) -> io::Result<ViewFile> {
        let mut view = original.map(parse).transpose()?.unwrap_or_default();
        for entry in &self.additions {
            if view
                .entries
                .iter()
                .any(|e| e.id == entry.id || e.anchor.link.path == entry.anchor.link.path)
            {
                return Err(self.conflict());
            }
            view.insert_by_id(entry.clone());
        }
        Ok(view)
    }

    fn current_view_hash(&self, dir: &Path) -> io::Result<Option<String>> {
        Ok(optional_bytes(dir, &view_path(&self.file, TAG_VIEW))?
            .as_deref()
            .map(structure::content_hash))
    }

    pub(crate) fn finish(&self, root: &Path) -> io::Result<()> {
        let dir = root.join(ARDENT_DIR);
        let file = Path::new(&self.file);
        let source_file = source_insertion::open_project_file(root, file)?;
        let bytes = source::read(
            &source_file,
            source_file.metadata()?.len(),
            MAX_SOURCE_BYTES,
        )?;
        if structure::content_hash(&bytes) != self.source_after {
            return Err(self.conflict());
        }
        layout::sync_dir(root.join(file).parent().ok_or_else(|| self.conflict())?)?;
        let path = view_path(&self.file, TAG_VIEW);
        let raw = optional_bytes(&dir, &path)?;
        let digest = raw.as_deref().map(structure::content_hash);
        if digest.as_ref() != Some(&self.view_after) {
            if digest != self.view_before {
                return Err(self.conflict());
            }
            check_view_access(&dir, &path, raw.as_deref())?;
            let view = self.updated_view(raw.as_deref())?;
            let encoded = files::serialize(&view, MAX_SOURCE_BYTES)?;
            parse(encoded.as_bytes())?;
            if structure::content_hash(encoded.as_bytes()) != self.view_after {
                return Err(self.conflict());
            }
            let mut stored = files::Stored {
                digest,
                ..Default::default()
            };
            stored.save(&dir, &path, view)?;
        } else {
            // A prior rename may have succeeded just before the directory flush failed.
            layout::sync_dir(dir.join(&path).parent().ok_or_else(|| self.conflict())?)?;
        }
        self.discard(root)
    }

    pub(crate) fn discard(&self, root: &Path) -> io::Result<()> {
        let dir = root.join(ARDENT_DIR);
        fs::remove_file(dir.join(RECEIPT))?;
        layout::sync_dir(&dir)
    }
}

#[cfg(test)]
mod tests;
