//! Preserve the identities of authored entries while a verified permutation changes their paths.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::{outline, structure, yaml};
use ardent_format::MAX_SOURCE_BYTES;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::{files, parse, read_regular};
use crate::staging::Stage;
use crate::sync::{actions, source, source_insertion};

const RECORD: &str = ".pending-reorder.yaml";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Revisions {
    before: String,
    after: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::sync) struct Receipt {
    schema: u32,
    file: String,
    source: Revisions,
    paths: BTreeMap<String, String>,
    views: BTreeMap<PathBuf, Revisions>,
}

pub(in crate::sync) fn require_settled(root: &Path) -> io::Result<()> {
    match fs::symlink_metadata(root.join(ARDENT_DIR).join(RECORD)) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
        Ok(_) => Err(io::Error::other(
            "An interrupted reorder needs recovery. Run ardent sync.",
        )),
    }
}

pub(in crate::sync) fn stage(
    root: &Path,
    file: &str,
    original: &[u8],
    candidate: &[u8],
    paths: &BTreeMap<String, String>,
    approved: &actions::TagRevisions,
    verify_source: impl FnOnce() -> io::Result<()>,
) -> io::Result<Option<Receipt>> {
    if paths.is_empty() {
        return Ok(None);
    }
    let dir = root.join(ARDENT_DIR);
    let mut errors = Vec::new();
    let (all, unreadable) = files::discover(&dir, Default::default(), &mut errors)?;
    if !unreadable.is_empty() {
        return Err(io::Error::other(format!(
            "Cannot check saved references: {}",
            errors.join(", ")
        )));
    }
    let mut views = BTreeMap::new();
    for (path, mut stored) in all {
        if !stored.view.remap_node_paths(paths) {
            continue;
        }
        let encoded = files::serialize(&stored.view, MAX_SOURCE_BYTES)?;
        parse(encoded.as_bytes())?;
        let original_view = read_regular(&dir, &path)?;
        let before = structure::content_hash(&original_view);
        if Some(&before) != stored.digest.as_ref()
            || approved
                .get(&path)
                .is_some_and(|expected| expected != &stored.digest)
        {
            return Err(conflict(&path));
        }
        source_insertion::Target::open(&dir, &path, &original_view)?;
        stored.preflight_save(&dir, &path)?;
        let after = structure::content_hash(encoded.as_bytes());
        views.insert(path, Revisions { before, after });
    }
    if views.is_empty() {
        return Ok(None);
    }
    if files::pending_endpoints(&dir)?
        .iter()
        .any(|path| views.contains_key(path))
    {
        return Err(io::Error::other(
            "Run ardent sync to finish the pending view move before reordering.",
        ));
    }
    let receipt = Receipt {
        schema: 1,
        file: file.into(),
        source: Revisions {
            before: structure::content_hash(original),
            after: structure::content_hash(candidate),
        },
        paths: paths.clone(),
        views,
    };
    receipt.validate()?;
    let encoded = yaml::to_string(&receipt)?;
    if encoded.len() > MAX_SOURCE_BYTES {
        return Err(io::Error::other(
            "The reorder recovery record exceeds the size limit",
        ));
    }
    let private = Stage::new(&layout::create_dir(&dir, "cache/tmp")?)?;
    let mut record = NamedTempFile::new_in(private.path())?;
    record.write_all(encoded.as_bytes())?;
    record.as_file().sync_all()?;
    require_settled(root)?;
    receipt.check_original_views(&dir)?;
    verify_source()?;
    record
        .persist_noclobber(dir.join(RECORD))
        .map_err(|e| e.error)?;
    // For different source bytes, make recovery durable before allowing source replacement.
    // For identical bytes the rename already committed the move, so finish reports a flush error as committed.
    if original != candidate {
        layout::sync_dir(&dir)?;
    }
    Ok(Some(receipt))
}

fn conflict(path: &Path) -> io::Error {
    io::Error::other(format!(
        "Cannot reconcile reorder at {}. The external edit is preserved.",
        path.display()
    ))
}

impl Receipt {
    fn validate(&self) -> io::Result<()> {
        let normal = |path: &Path| {
            path.components()
                .all(|c| matches!(c, Component::Normal(n) if n != ".git" && n != ARDENT_DIR))
        };
        let destinations: BTreeSet<_> = self.paths.values().collect();
        if self.file.is_empty()
            || !normal(Path::new(&self.file))
            || self.paths.is_empty()
            || self.views.is_empty()
            || destinations.len() != self.paths.len()
            || self.paths.iter().any(|(old, new)| {
                old == new
                    || [old, new].into_iter().any(|p| {
                        outline::parent_path(p).is_none() || actions::source_file(p) != self.file
                    })
            })
            || self.views.keys().any(|path| {
                !normal(path)
                    || !path.starts_with("views")
                    || path.components().count() < 3
                    || path.extension().is_none_or(|ext| ext != "yaml")
            })
        {
            return Err(io::Error::other("Invalid saved reorder record"));
        }
        Ok(())
    }

    fn check_original_views(&self, dir: &Path) -> io::Result<()> {
        for (path, rev) in &self.views {
            let bytes = read_regular(dir, path)
                .map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?;
            if structure::content_hash(&bytes) != rev.before {
                return Err(conflict(path));
            }
        }
        Ok(())
    }

    fn current_source(&self, root: &Path) -> io::Result<String> {
        let file = source_insertion::open_project_file(root, Path::new(&self.file))?;
        let bytes = source::read(&file, file.metadata()?.len(), MAX_SOURCE_BYTES)?;
        Ok(structure::content_hash(&bytes))
    }

    pub(in crate::sync) fn finish(&self, root: &Path) -> io::Result<()> {
        self.finish_with(root, layout::sync_dir)
    }

    fn finish_with(
        &self,
        root: &Path,
        sync_record_directory: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let dir = root.join(ARDENT_DIR);
        if self.source.before == self.source.after {
            sync_record_directory(&dir)?;
        }
        if self.current_source(root)? != self.source.after {
            return Err(conflict(Path::new(&self.file)));
        }
        if let Some(parent) = root.join(&self.file).parent() {
            layout::sync_dir(parent)?;
        }
        for (path, rev) in &self.views {
            let bytes = read_regular(&dir, path)
                .map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?;
            let digest = structure::content_hash(&bytes);
            if digest == rev.after {
                if let Some(parent) = dir.join(path).parent() {
                    layout::sync_dir(parent)?;
                }
                continue;
            }
            if digest != rev.before {
                return Err(conflict(path));
            }
            let mut view = parse(&bytes)?;
            view.remap_node_paths(&self.paths);
            let encoded = files::serialize(&view, MAX_SOURCE_BYTES)?;
            if structure::content_hash(encoded.as_bytes()) != rev.after {
                return Err(conflict(path));
            }
            source_insertion::Target::open(&dir, path, &bytes)?;
            files::Stored {
                digest: Some(digest),
                ..Default::default()
            }
            .save(&dir, path, view)?;
        }
        self.discard(root)
    }

    pub(in crate::sync) fn track(&self, approved: &mut actions::TagRevisions) {
        for (path, rev) in &self.views {
            if let Some(expected) = approved.get_mut(path) {
                *expected = Some(rev.after.clone());
            }
        }
    }

    pub(in crate::sync) fn discard(&self, root: &Path) -> io::Result<()> {
        let dir = root.join(ARDENT_DIR);
        fs::remove_file(dir.join(RECORD))?;
        layout::sync_dir(&dir)
    }
}

pub(in crate::sync) fn recover(root: &Path) -> io::Result<()> {
    let dir = root.join(ARDENT_DIR);
    let bytes = match read_regular(&dir, Path::new(RECORD)) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    let receipt: Receipt = yaml::read(std::str::from_utf8(&bytes).map_err(io::Error::other)?, 1)
        .map_err(io::Error::other)?;
    receipt.validate()?;
    let current = receipt.current_source(root)?;
    // For byte-identical siblings the durable record itself commits the reviewed permutation.
    if current == receipt.source.after {
        return receipt.finish(root);
    }
    if current != receipt.source.before {
        return Err(conflict(Path::new(&receipt.file)));
    }
    receipt.check_original_views(&dir)?;
    receipt.discard(root)
}

#[cfg(test)]
mod tests;
