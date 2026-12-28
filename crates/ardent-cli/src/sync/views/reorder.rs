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

use super::files::conflict;
use super::reconcile::Publication;
use super::transfer::{Projection, Rewritten};
use super::{files, parse, parse_view, read_regular, tags};
use crate::staging::Stage;
use crate::sync::settings;
use crate::sync::source_insertion::{FileIdentity, Replacement, Target};
use crate::sync::{actions, config_references, source, source_insertion};
use ardent_core::tags::TagDefinitions;
use ardent_core::view::ViewFile;

mod effects;
mod project;
pub(in crate::sync) use effects::{Document, Effects};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    heading: Option<Heading>,
    #[serde(skip)]
    record_digest: Option<String>,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(untagged, deny_unknown_fields)]
enum Heading {
    Checked {
        checksum: String,
        replacements: Publication,
    },
    Previous(Publication),
}

impl Heading {
    fn plan(&self) -> &Publication {
        match self {
            Self::Checked { replacements, .. } | Self::Previous(replacements) => replacements,
        }
    }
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
    files::removal::require_settled(&root.join(ARDENT_DIR))?;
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
    (approved, definitions, prepared): (&actions::TagRevisions, &TagDefinitions, Option<&Effects>),
    (target, replacement): (&Target<'_>, Option<&Replacement>),
) -> io::Result<Option<Receipt>> {
    if paths.is_empty() && deleted.is_none() && (prepared.is_none() || original == candidate) {
        return Ok(None);
    }
    let dir = root.join(ARDENT_DIR);
    let fresh;
    let effects = match prepared {
        Some(effects) => effects,
        None => {
            fresh = Relocation::new(paths, deleted, definitions).prepare(
                &dir,
                &Rewritten::default(),
                None,
            )?;
            &fresh
        }
    };
    for (path, before) in effects.reconciliation.files() {
        if approved
            .get(path)
            .is_some_and(|expected| expected != before)
        {
            return Err(conflict(path));
        }
    }
    let heading = prepared.map(|effects| effects.reconciliation.publication());
    let mut views = BTreeMap::new();
    let mut config = None;
    for (path, encoded) in &effects.writes {
        let original = read_regular(&dir, path).map_err(|error| files::at_path(path, error))?;
        let before = structure::content_hash(&original);
        if effects.original.get(path) != Some(&before)
            || approved
                .get(path)
                .is_some_and(|expected| expected.as_ref() != Some(&before))
        {
            return Err(conflict(path));
        }
        if heading.is_some() {
            continue;
        }
        Target::open(&dir, path, &original)?.stage(encoded.as_bytes())?;
        let revisions = Revisions {
            before,
            after: structure::content_hash(encoded.as_bytes()),
        };
        if path == Path::new(config::FILE_NAME) {
            config = Some(revisions);
        } else {
            views.insert(path.clone(), revisions);
        }
    }
    let no_replacements =
        views.is_empty() && config.is_none() && heading.is_none_or(Publication::is_empty);
    if no_replacements && effects.reconciliation.files().is_empty() {
        return Ok(None);
    }
    if files::pending_endpoints(&dir)?.iter().any(|path| {
        effects.writes.contains_key(path) || effects.reconciliation.files().contains_key(path)
    }) {
        return Err(io::Error::other(
            "Run ardent sync to finish the pending view move before reordering.",
        ));
    }
    if no_replacements {
        return Ok(None);
    }
    let before = target.identity()?;
    let mut receipt = Receipt {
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
            fingerprints: effects
                .used
                .iter()
                .cloned()
                .filter_map(|path| {
                    let fingerprint = original.fingerprints.get(&path)?.clone();
                    Some((path, fingerprint))
                })
                .collect(),
        }),
        config,
        fixed_string_fields: if heading.is_none() {
            effects.recorded_strings.clone()
        } else {
            None
        },
        views,
        heading: None,
        record_digest: None,
    };
    if let Some(plan) = heading {
        receipt.heading = Some(Heading::Checked {
            checksum: receipt.checksum(plan)?,
            replacements: plan.clone(),
        });
    }
    let encoded = yaml::to_string(&receipt)?;
    if encoded.len() > MAX_SOURCE_BYTES {
        return Err(io::Error::other(
            "The reorder recovery record exceeds the size limit",
        ));
    }
    if let Some(publication) = heading {
        let saved = read_receipt(&encoded)?;
        if !matches!(saved, Pending::Source(saved) if saved.heading == receipt.heading && saved.validate().is_ok())
        {
            return Err(io::Error::other(
                "Cannot preserve the reviewed heading replacements",
            ));
        }
        publication.validate(&dir)?;
        publication.preflight(&dir)?;
    } else {
        receipt.validate()?;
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
    if original != candidate
        && let Err(error) = layout::sync_dir(&dir)
    {
        receipt.discard(root)?;
        return Err(error);
    }
    if receipt.heading.is_some() {
        receipt.record_digest = Some(structure::content_hash(encoded.as_bytes()));
    }
    Ok(Some(receipt))
}

impl Receipt {
    fn checksum(&self, plan: &Publication) -> io::Result<String> {
        let mut digest = blake3::Hasher::new();
        serde_json::to_writer(
            &mut digest,
            &(
                &self.schema,
                &self.file,
                &self.source,
                &self.identities,
                &self.paths,
                plan,
            ),
        )?;
        Ok(digest.finalize().to_hex().to_string())
    }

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
            || (self.paths.is_empty() && self.deleted.is_none() && self.heading.is_none())
            || (self.views.is_empty() && self.config.is_none() && self.heading.is_none())
            || self.heading.as_ref().is_some_and(|heading| {
                heading.plan().is_empty()
                    || self.identities.is_none()
                    || self.deleted.is_some()
                    || self.config.is_some()
                    || !self.views.is_empty()
                    || self.fixed_string_fields.is_some()
            })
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
        if let Some(Heading::Checked {
            checksum,
            replacements,
        }) = &self.heading
            && *checksum != self.checksum(replacements)?
        {
            return Err(io::Error::other(format!(
                "{RECORD}: incomplete or damaged heading plan"
            )));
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

    fn check_record(&self, dir: &Path) -> io::Result<()> {
        if let Some(expected) = &self.record_digest {
            files::check_revision(dir, Path::new(RECORD), Some(expected))?;
        }
        Ok(())
    }

    pub(in crate::sync) fn check_original_files(&self, dir: &Path) -> io::Result<()> {
        self.check_record(dir)?;
        if let Some(heading) = &self.heading {
            return heading.plan().originals(dir);
        }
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
        sync_directory: impl Fn(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let dir = root.join(ARDENT_DIR);
        if self.source.before == self.source.after {
            sync_directory(&dir)?;
        }
        let (identity, digest) = self.current_source(root)?;
        if !self.is_published_source(identity, &digest) {
            return Err(conflict(Path::new(&self.file)));
        }
        if let Some(parent) = root.join(&self.file).parent() {
            layout::sync_dir(parent)?;
        }
        if let Some(heading) = &self.heading {
            self.check_record(&dir)?;
            heading.plan().publish(&dir, &sync_directory, |_| Ok(()))?;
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
            // The receipt hash distinguishes heading edits from older writes that moved every cached link.
            if self.deleted.is_none() && view.remap_heading(&self.paths, fields) {
                if let Ok(text) = files::serialize(&view, MAX_SOURCE_BYTES)
                    && structure::content_hash(text.as_bytes()) == after
                {
                    return Ok(text);
                }
                view = parse_view(path, bytes)?;
            }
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
        self.check_record(&dir)?;
        fs::remove_file(dir.join(RECORD))?;
        layout::sync_dir(&dir)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Pending {
    Source(Box<Receipt>),
    Property(property::Receipt),
}

fn read_receipt(text: &str) -> io::Result<Pending> {
    yaml::read(text, 1).map_err(io::Error::other)
}

pub(in crate::sync) fn recover(root: &Path) -> io::Result<()> {
    let dir = root.join(ARDENT_DIR);
    files::removal::recover(&dir)?;
    let bytes = match read_regular(&dir, Path::new(RECORD)) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
    let mut receipt = match read_receipt(text)? {
        Pending::Source(receipt) => receipt,
        Pending::Property(receipt) => return receipt.recover(&dir, text),
    };
    receipt.validate()?;
    if receipt.heading.is_some() {
        receipt.record_digest = Some(structure::content_hash(&bytes));
    }
    let (identity, current) = receipt.current_source(root)?;
    // For byte-identical siblings the durable record itself commits the reviewed permutation.
    if receipt.is_published_source(identity, &current) {
        if let Some(heading) = &receipt.heading {
            heading.plan().validate(&dir)?;
        }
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
    // Heading publication starts with the source exchange. Until then no view is ours to restore.
    if receipt.heading.is_some() {
        return receipt.discard(root);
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
