//! Exact authored changes stored with the private workspace approval.
use super::{files, identity, parse_view, read_regular, tags};
use crate::sync::{actions, config_references, source_insertion::Target};
use ardent_core::{
    config,
    layout::ARDENT_DIR,
    structure,
    tags::TagDefinitions,
    view::{AnchorIndex, ViewFile},
};
use ardent_format::MAX_SOURCE_BYTES;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::sync) struct Transfer {
    pub paths: BTreeMap<String, String>,
    pub notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_digest: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub completed: BTreeSet<PathBuf>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    donors: BTreeMap<PathBuf, PathBuf>,
    #[serde(skip)]
    positions: BTreeMap<String, (Option<String>, Option<String>)>,
    original: BTreeMap<PathBuf, String>,
    writes: BTreeMap<PathBuf, Option<String>>,
}

#[derive(Clone, Default)]
pub(in crate::sync) struct Projection(BTreeMap<PathBuf, Option<String>>);

impl Projection {
    pub fn stage(&mut self, transfer: &Transfer) {
        self.0.extend(transfer.writes.clone());
    }

    fn load(&self, dir: &Path) -> io::Result<(files::Files, Vec<u8>)> {
        let mut errors = Vec::new();
        let (mut all, unreadable) = files::discover(dir, Default::default(), &mut errors)?;
        if !unreadable.is_empty() {
            return Err(io::Error::other(errors.join(", ")));
        }
        let config = Path::new(config::FILE_NAME);
        let mut bytes = read_regular(dir, config)?;
        for (path, text) in &self.0 {
            if path == config {
                bytes = text
                    .as_ref()
                    .ok_or_else(|| conflict(path))?
                    .as_bytes()
                    .to_vec();
            } else if let Some(text) = text {
                all.insert(
                    path.clone(),
                    files::Stored {
                        view: parse_view(path, text.as_bytes())?,
                        digest: Some(structure::content_hash(text.as_bytes())),
                    },
                );
            } else {
                all.remove(path);
            }
        }
        Ok((all, bytes))
    }

    pub fn settings_revision(&self) -> Option<String> {
        self.0
            .get(Path::new(config::FILE_NAME))?
            .as_ref()
            .map(|text| structure::content_hash(text.as_bytes()))
    }
}

fn revisions(all: &files::Files) -> BTreeMap<PathBuf, String> {
    all.iter()
        .filter_map(|(path, file)| Some((path.clone(), file.digest.clone()?)))
        .collect()
}

fn conflict(path: &Path) -> io::Error {
    io::Error::other(format!(
        "{} changed during subtree transfer. Run ardent sync after reconciling the edit.",
        path.display()
    ))
}

fn remap_views(
    all: &mut files::Files,
    paths: &BTreeMap<String, String>,
    definitions: &TagDefinitions,
    index: &AnchorIndex<'_>,
    donors: &mut BTreeMap<PathBuf, PathBuf>,
) -> io::Result<BTreeSet<PathBuf>> {
    let fixed = definitions.fixed_string_fields();
    let mut changed = BTreeSet::new();
    let mut arriving = Vec::new();
    for (path, stored) in all.iter_mut() {
        if !stored
            .view
            .remap_after_deletion(paths, None, tags::is_tag_file(path).then_some(&fixed))
        {
            continue;
        }
        changed.insert(path.clone());
        let name = path.file_name().ok_or_else(|| conflict(path))?;
        let mut retained = Vec::new();
        for entry in std::mem::take(&mut stored.view.entries) {
            let target = &entry.anchor.link.path;
            let owner = actions::source_file(target);
            let destination = Path::new("views").join(owner).join(name);
            if destination != *path
                && paths.values().any(|new| {
                    target == new
                        || target
                            .strip_prefix(new)
                            .is_some_and(|tail| tail.starts_with('/'))
                })
            {
                donors.insert(destination.clone(), path.clone());
                arriving.push((destination, entry));
            } else {
                retained.push(entry)
            }
        }
        stored.view.entries = retained;
    }
    for (path, entry) in arriving {
        changed.insert(path.clone());
        let view = &mut all.entry(path.clone()).or_default().view;
        if view.entries.iter().any(|e| {
            e.id.is_some() && e.id == entry.id
                || tags::is_tag_file(&path) && e.anchor.link.path == entry.anchor.link.path
        }) {
            return Err(conflict(&path));
        }
        view.insert_by_id(entry);
    }
    // Sync refreshes surviving parents and references even when their paths have not changed.
    for (path, stored) in all.iter_mut() {
        let project = tags::is_tag_file(path).then_some(&fixed);
        for entry in &mut stored.view.entries {
            let previous = entry.clone();
            index.resolve_exact(&mut entry.anchor.link);
            index.resolve_exact_refs(entry, project);
            if *entry != previous {
                changed.insert(path.clone());
            }
        }
    }
    Ok(changed)
}

impl Transfer {
    pub fn prepare(
        root: &Path,
        paths: BTreeMap<String, String>,
        definitions: &TagDefinitions,
        projection: &Projection,
        index: &AnchorIndex<'_>,
    ) -> io::Result<Self> {
        let dir = root.join(ARDENT_DIR);
        let (mut all, bytes) = projection.load(&dir)?;
        let mut original = revisions(&all);
        let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
        let positions = |files: &files::Files, text: &str| -> io::Result<_> {
            Ok(identity::position_hashes(
                files,
                &config_references::yaml::occurrences(text)?,
                definitions,
            ))
        };
        let before = positions(&all, text)?;
        let mut donors = BTreeMap::new();
        let changed = remap_views(&mut all, &paths, definitions, index, &mut donors)?;
        if files::pending_endpoints(&dir)?
            .iter()
            .any(|p| changed.contains(p))
        {
            return Err(io::Error::other(
                "Run ardent sync to finish the pending view move.",
            ));
        }
        let mut writes = BTreeMap::new();
        for path in changed {
            let view = &all[&path].view;
            let text = if view.entries.is_empty() {
                None
            } else {
                let text = files::serialize(view, MAX_SOURCE_BYTES)?;
                parse_view(&path, text.as_bytes())?;
                Some(text)
            };
            writes.insert(path, text);
        }
        let config = PathBuf::from(config::FILE_NAME);
        let remapped = config_references::remap(text, &paths, None)?;
        let updated = config_references::resolve_text(&remapped, index, false)?;
        let after = positions(&all, &updated)?;
        let positions = before
            .keys()
            .chain(after.keys())
            .filter(|file| before.get(*file) != after.get(*file))
            .map(|file| {
                (
                    file.clone(),
                    (before.get(file).cloned(), after.get(file).cloned()),
                )
            })
            .collect();
        original.insert(config.clone(), structure::content_hash(&bytes));
        if text != updated {
            writes.insert(config, Some(updated));
        }
        Ok(Self {
            notes: vec![],
            semantic_digest: None,
            completed: BTreeSet::new(),
            paths,
            donors,
            positions,
            original,
            writes,
        })
    }

    pub fn advance_positions(&self, revisions: &mut BTreeMap<String, String>) {
        for (file, (before, after)) in &self.positions {
            let Some(revision) = revisions.get_mut(file).filter(|r| r.contains(':')) else {
                continue;
            };
            let base = match before {
                Some(hash) => {
                    let Some(base) = revision.strip_suffix(&format!(":{hash}")) else {
                        continue;
                    };
                    base.to_owned()
                }
                None => revision.clone(),
            };
            *revision = identity::with_suffix(base, after.clone());
        }
    }

    fn current(dir: &Path, projection: &Projection) -> io::Result<BTreeMap<PathBuf, String>> {
        let (all, bytes) = projection.load(dir)?;
        let mut current = revisions(&all);
        let path = PathBuf::from(config::FILE_NAME);
        current.insert(path, structure::content_hash(&bytes));
        Ok(current)
    }

    pub fn verify(&self, root: &Path, projection: &Projection) -> io::Result<()> {
        let dir = root.join(ARDENT_DIR);
        let current = Self::current(&dir, projection)?;
        if let Some(path) = current
            .keys()
            .chain(self.original.keys())
            .find(|p| current.get(*p) != self.original.get(*p))
        {
            return Err(conflict(path));
        }
        Ok(())
    }

    pub fn preflight(&self, root: &Path) -> io::Result<()> {
        self.verify(root, &Projection::default())?;
        let dir = root.join(ARDENT_DIR);
        for (path, text) in &self.writes {
            let original = self
                .original
                .get(path)
                .map(|_| read_regular(&dir, path))
                .transpose()?;
            files::Stored {
                digest: self.original.get(path).cloned(),
                ..Default::default()
            }
            .preflight_from(
                &dir,
                path,
                self.donors.get(path).unwrap_or(path),
                original.as_deref(),
                text.as_deref().unwrap_or_default().as_bytes(),
            )?;
        }
        Ok(())
    }

    pub fn staged_tags(&self, file: &str) -> io::Result<Option<(Option<String>, ViewFile)>> {
        let path = Path::new("views").join(file).join("@tags.yaml");
        self.writes
            .get(&path)
            .map(|text| {
                let view = text
                    .as_ref()
                    .map(|t| parse_view(&path, t.as_bytes()))
                    .transpose()?
                    .unwrap_or_default();
                Ok((self.original.get(&path).cloned(), view))
            })
            .transpose()
    }

    fn verify_receivers(&self, dir: &Path, source: &Path) -> io::Result<()> {
        for (receiver, donor) in &self.donors {
            if donor != source {
                continue;
            }
            let expected = self
                .writes
                .get(receiver)
                .and_then(Option::as_ref)
                .ok_or_else(|| conflict(receiver))?;
            if read_regular(dir, receiver)? != expected.as_bytes() {
                return Err(conflict(receiver));
            }
        }
        Ok(())
    }

    pub fn publish(
        &self,
        root: &Path,
        approved: &mut actions::TagRevisions,
        checkpoint: impl Fn(&Path) -> io::Result<()>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let dir = root.join(ARDENT_DIR);
        let current = Self::current(&dir, &Projection::default())?;
        let mut pending = Vec::new();
        for path in current
            .keys()
            .chain(self.original.keys())
            .chain(self.writes.keys())
            .collect::<BTreeSet<_>>()
        {
            let Some(text) = self.writes.get(path) else {
                if current.get(path) != self.original.get(path) {
                    return Err(conflict(path));
                }
                continue;
            };
            let after = text.as_ref().map(|t| structure::content_hash(t.as_bytes()));
            if let Some(expected) = approved.get_mut(path) {
                *expected = after.clone()
            }
            if current.get(path) == after.as_ref() {
                if !self.completed.contains(path) {
                    checkpoint(path)?;
                }
                continue;
            }
            if self.completed.contains(path) || current.get(path) != self.original.get(path) {
                return Err(conflict(path));
            }
            pending.push((path, text));
        }
        // Write receiving views before removing the last copy of any entry.
        pending.sort_by_key(|(path, _)| !self.donors.contains_key(*path));
        for (path, text) in pending {
            if !active() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    format!("Run ardent sync to finish moving {}", path.display()),
                ));
            }
            if path == Path::new(config::FILE_NAME) {
                let bytes = read_regular(&dir, path)?;
                if Some(&structure::content_hash(&bytes)) != self.original.get(path) {
                    return Err(conflict(path));
                }
                Target::open(&dir, path, &bytes)?.replace(
                    &bytes,
                    text.as_ref().ok_or_else(|| conflict(path))?.as_bytes(),
                )?;
            } else {
                let view = text
                    .as_ref()
                    .map(|t| parse_view(path, t.as_bytes()))
                    .transpose()?
                    .unwrap_or_default();
                files::Stored {
                    digest: self.original.get(path).cloned(),
                    ..Default::default()
                }
                .publish(
                    &dir,
                    path,
                    view,
                    self.donors.get(path).unwrap_or(path),
                    text.as_deref().unwrap_or_default(),
                    || self.verify_receivers(&dir, path),
                )?;
            }
            checkpoint(path)?;
        }
        Ok(())
    }
}
