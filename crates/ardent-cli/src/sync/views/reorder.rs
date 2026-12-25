//! Keep view entries and project references attached to their nodes during verified path changes.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::{config, outline, structure, view::DeletedSubtree, yaml};
use ardent_format::MAX_SOURCE_BYTES;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::{files, parse, parse_view, read_regular, tags};
use crate::staging::Stage;
use crate::sync::settings;
use crate::sync::source_insertion::{FileIdentity, Replacement, Target};
use crate::sync::{actions, config_references, source, source_insertion};
use ardent_core::tags::TagDefinitions;
use ardent_core::view::ViewFile;

pub(in crate::sync) mod property;

const RECORD: &str = ".pending-reorder.yaml";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Revisions<T> {
    before: T,
    after: T,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::sync) struct Receipt {
    schema: u32,
    file: String,
    source: Revisions<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    identities: Option<Revisions<FileIdentity>>,
    paths: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deleted: Option<DeletedSubtree>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    config: Option<Revisions<String>>,
    #[serde(
        default,
        rename = "fixed-string-fields",
        skip_serializing_if = "Option::is_none"
    )]
    fixed_string_fields: Option<BTreeSet<String>>,
    views: BTreeMap<PathBuf, Revisions<String>>,
}

/// Apply a verified change of node paths once to each original document.
pub(in crate::sync) struct Relocation<'a> {
    paths: &'a BTreeMap<String, String>,
    deleted: Option<&'a DeletedSubtree>,
    literals: BTreeSet<String>,
}

impl<'a> Relocation<'a> {
    pub(in crate::sync) fn new(
        paths: &'a BTreeMap<String, String>,
        deleted: Option<&'a DeletedSubtree>,
        definitions: &TagDefinitions,
    ) -> Self {
        Self {
            paths,
            deleted,
            literals: definitions.fixed_string_fields(),
        }
    }

    pub(in crate::sync) fn tags(&self, view: &mut ViewFile) -> bool {
        view.remap_after_deletion(self.paths, self.deleted, Some(&self.literals))
    }

    pub(super) fn view(&self, path: &Path, view: &mut ViewFile) -> bool {
        if tags::is_tag_file(path) {
            self.tags(view)
        } else {
            view.remap_after_deletion(self.paths, self.deleted, None)
        }
    }

    pub(super) fn config(&self, text: &str) -> io::Result<Option<String>> {
        let updated = config_references::remap(text, self.paths, self.deleted)?;
        Ok((updated != text).then_some(updated))
    }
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
    (paths, deleted): (&BTreeMap<String, String>, Option<&DeletedSubtree>),
    (approved, definitions): (&actions::TagRevisions, &TagDefinitions),
    (target, replacement): (&Target<'_>, Option<&Replacement>),
) -> io::Result<Option<Receipt>> {
    if paths.is_empty() && deleted.is_none() {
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
    let mut used = BTreeSet::new();
    let relocation = Relocation::new(paths, deleted, definitions);
    let mut recorded_strings = None;
    for (path, mut stored) in all {
        let project = tags::is_tag_file(&path).then_some(&relocation.literals);
        if let Some(deleted) = deleted {
            for entry in &stored.view.entries {
                entry.visit_node_paths(project, |p| {
                    if deleted.fingerprints.contains_key(p) {
                        used.insert(p.to_owned());
                    }
                });
            }
        }
        if !relocation.view(&path, &mut stored.view) {
            continue;
        }
        if let Some(project_fields) = project {
            recorded_strings.get_or_insert_with(BTreeSet::new).extend(
                stored
                    .view
                    .entries
                    .iter()
                    .flat_map(|entry| entry.fields.keys())
                    .filter(|key| project_fields.contains(*key))
                    .cloned(),
            );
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
        let view_target = Target::open(&dir, &path, &original_view)?;
        view_target.stage(encoded.as_bytes())?;
        let after = structure::content_hash(encoded.as_bytes());
        views.insert(path, Revisions { before, after });
    }
    let config = stage_config(&dir, &relocation, &mut used)?;
    if views.is_empty() && config.is_none() {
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
    let before = target.identity()?;
    let receipt = Receipt {
        schema: 1,
        identities: Some(Revisions {
            before,
            after: replacement.map_or(before, |staged| staged.identity),
        }),
        file: file.into(),
        source: Revisions {
            before: structure::content_hash(original),
            after: structure::content_hash(candidate),
        },
        paths: paths.clone(),
        deleted: deleted.map(|original| DeletedSubtree {
            root: original.root.clone(),
            id: original.id.clone(),
            fingerprints: used
                .into_iter()
                .filter_map(|path| {
                    let fingerprint = original.fingerprints.get(&path)?.clone();
                    Some((path, fingerprint))
                })
                .collect(),
        }),
        config,
        fixed_string_fields: recorded_strings,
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
    receipt.check_original_files(&dir)?;
    target.verify(original)?;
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

fn stage_config(
    dir: &Path,
    relocation: &Relocation<'_>,
    used: &mut BTreeSet<String>,
) -> io::Result<Option<Revisions<String>>> {
    let path = Path::new(config::FILE_NAME);
    let bytes = read_regular(dir, path)?;
    let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
    let Some(updated) = relocation.config(text)? else {
        return Ok(None);
    };
    if let Some(deleted) = relocation.deleted {
        used.extend(
            config_references::yaml::paths(text)?
                .into_iter()
                .filter(|path| deleted.fingerprints.contains_key(path)),
        );
    }
    Target::open(dir, path, &bytes)?.stage(updated.as_bytes())?;
    Ok(Some(Revisions {
        before: structure::content_hash(&bytes),
        after: structure::content_hash(updated.as_bytes()),
    }))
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
        let needs_identity = self.source.before == self.source.after
            || self.config.is_some()
            || self.deleted.is_some()
            || self.fixed_string_fields.is_some();
        if (needs_identity && self.identities.is_none())
            || (self.fixed_string_fields.is_some()
                && !self.views.keys().any(|path| tags::is_tag_file(path)))
            || self.deleted.as_ref().is_some_and(|deleted| {
                !deleted.is_valid()
                    || outline::parent_path(&deleted.root).is_none()
                    || actions::source_file(&deleted.root) != self.file
                    || self.source.before == self.source.after
                    || self.paths.keys().any(|path| deleted.contains(path))
            })
            || self.file.is_empty()
            || !normal(Path::new(&self.file))
            || (self.paths.is_empty() && self.deleted.is_none())
            || (self.views.is_empty() && self.config.is_none())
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

    fn files(&self) -> impl Iterator<Item = (&Path, &Revisions<String>)> {
        self.config
            .iter()
            .map(|revision| (Path::new(config::FILE_NAME), revision))
            .chain(
                self.views
                    .iter()
                    .map(|(path, revision)| (path.as_path(), revision)),
            )
    }

    pub(super) fn remapped_bytes(
        &self,
        dir: &Path,
        path: &Path,
        bytes: &[u8],
    ) -> io::Result<Option<String>> {
        let Some(revision) = self.views.get(path) else {
            return Ok(None);
        };
        let text = self.remap_view(dir, path, bytes, &revision.after)?;
        if structure::content_hash(bytes) != revision.before
            || structure::content_hash(text.as_bytes()) != revision.after
        {
            return Err(conflict(path));
        }
        Ok(Some(text))
    }

    pub(in crate::sync) fn check_original_files(&self, dir: &Path) -> io::Result<()> {
        for (path, rev) in self.files() {
            let bytes = read_regular(dir, path)
                .map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?;
            if structure::content_hash(&bytes) != rev.before {
                return Err(conflict(path));
            }
        }
        Ok(())
    }

    fn current_source(&self, root: &Path) -> io::Result<(FileIdentity, String)> {
        source_insertion::open_project_file(root, Path::new(&self.file))
            .and_then(|file| {
                let bytes = source::read(&file, file.metadata()?.len(), MAX_SOURCE_BYTES)?;
                Ok((FileIdentity::read(&file)?, structure::content_hash(&bytes)))
            })
            .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", self.file)))
    }

    fn is_published_source(&self, identity: FileIdentity, digest: &str) -> bool {
        self.source.after == digest
            && self
                .identities
                .as_ref()
                .is_none_or(|ids| ids.after == identity)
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
        let (identity, digest) = self.current_source(root)?;
        if !self.is_published_source(identity, &digest) {
            return Err(conflict(Path::new(&self.file)));
        }
        if let Some(parent) = root.join(&self.file).parent() {
            layout::sync_dir(parent)?;
        }
        for (path, rev) in self.files() {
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
            let encoded = if path == Path::new(config::FILE_NAME) {
                let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
                config_references::remap(text, &self.paths, self.deleted.as_ref())?
            } else {
                self.remap_view(&dir, path, &bytes, &rev.after)?
            };
            if structure::content_hash(encoded.as_bytes()) != rev.after {
                return Err(conflict(path));
            }
            Target::open(&dir, path, &bytes)?.replace(&bytes, encoded.as_bytes())?;
        }
        self.discard(root)
    }

    fn remap_view(&self, dir: &Path, path: &Path, bytes: &[u8], after: &str) -> io::Result<String> {
        let remap = |fields| {
            let mut view = parse_view(path, bytes)?;
            view.remap_after_deletion(&self.paths, self.deleted.as_ref(), fields);
            files::serialize(&view, MAX_SOURCE_BYTES)
        };
        if !tags::is_tag_file(path) {
            return remap(None);
        }
        if let Some(fields) = &self.fixed_string_fields {
            return remap(Some(fields));
        }
        // Older writers used both interpretations without recording which one they staged.
        let generic = remap(None);
        if generic
            .as_ref()
            .is_ok_and(|text| structure::content_hash(text.as_bytes()) == after)
        {
            return generic;
        }
        let config = read_regular(dir, Path::new(config::FILE_NAME))?;
        let text = std::str::from_utf8(&config).map_err(io::Error::other)?;
        let config =
            settings::project(dir, text, settings::Read::Browse).map_err(io::Error::other)?;
        remap(Some(&config.tag_definitions.fixed_string_fields()))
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
    let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Pending {
        Source(Box<Receipt>),
        Property(property::Receipt),
    }
    let receipt = match yaml::read(text, 1).map_err(io::Error::other)? {
        Pending::Source(receipt) => receipt,
        Pending::Property(receipt) => return receipt.recover(&dir, text),
    };
    receipt.validate()?;
    let (identity, current) = receipt.current_source(root)?;
    // For byte-identical siblings the durable record itself commits the reviewed permutation.
    if receipt.is_published_source(identity, &current) {
        return receipt.finish(root);
    }
    if current != receipt.source.before
        || receipt
            .identities
            .as_ref()
            .is_some_and(|ids| ids.before != identity)
    {
        return Err(conflict(Path::new(&receipt.file)));
    }
    receipt.check_original_files(&dir)?;
    // A creation may have staged additions against the remapped tag view.
    let path = super::view_path(&receipt.file, ardent_core::tags::TAG_VIEW);
    if let Some(view) = receipt.views.get(&path) {
        super::creation_store::cancel_unpublished(
            root,
            &receipt.file,
            &receipt.source.before,
            &receipt.source.after,
            &view.after,
        )?;
    }
    receipt.discard(root)
}

#[cfg(test)]
mod tests;
