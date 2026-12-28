//! Bind source actions to the authored identities occupying numbered sibling positions.
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::sync::{Arc, RwLock};

use ardent_core::{config, layout::ARDENT_DIR, outline, structure, tags::TagDefinitions, view};
use serde::Serialize;

use super::{
    files::{self, Files},
    read_regular,
};

mod sources;
use crate::sync::{Project, actions, config_references, settings, source, source_insertion};
pub(super) use sources::remember;

#[derive(Clone, Default)]
pub(crate) struct Snapshot(Arc<RwLock<BTreeMap<String, String>>>);

impl Snapshot {
    pub(crate) fn revision(&self, file: &str, base: String) -> String {
        let revisions = self.0.read().unwrap_or_else(|e| e.into_inner());
        with_suffix(base, revisions.get(file).cloned())
    }

    pub(in crate::sync) fn replace(&self, revisions: BTreeMap<String, String>) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = revisions;
    }
}

pub(crate) fn suffix(root: &Path, file: &str) -> io::Result<Option<String>> {
    Ok(read(root, &BTreeSet::from([file]))?.remove(file))
}

fn read(root: &Path, files: &BTreeSet<&str>) -> io::Result<BTreeMap<String, String>> {
    read_matching(root, files, |_| true)
}

fn read_matching(
    root: &Path,
    files: &BTreeSet<&str>,
    include: impl Fn(&str) -> bool,
) -> io::Result<BTreeMap<String, String>> {
    if files.is_empty() {
        return Ok(BTreeMap::new());
    }
    let views = sources::for_sources(root, files)?;
    let bytes = read_regular(root, Path::new(config::FILE_NAME))?;
    from_views(root, &views, &bytes, include)
}

fn from_views(
    root: &Path,
    views: &Files,
    bytes: &[u8],
    include: impl Fn(&str) -> bool,
) -> io::Result<BTreeMap<String, String>> {
    let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
    let config = settings::project(root, text, settings::Read::Browse).map_err(io::Error::other)?;
    let references = config_references::yaml::occurrences(text)?;
    Ok(matching_positions(
        views,
        &references,
        &config.tag_definitions,
        include,
    ))
}

/// Evidence for the numbered subtrees that identify the receiver, owners and rule inputs.
#[derive(Serialize)]
pub(in crate::sync) struct HeadingPositions {
    roots: BTreeSet<String>,
    hashes: BTreeMap<String, String>,
}

impl HeadingPositions {
    pub(in crate::sync) fn capture<'a>(
        dir: &Path,
        paths: impl Iterator<Item = &'a str>,
    ) -> io::Result<Self> {
        let roots = paths
            .filter_map(|path| {
                std::iter::successors(Some(path), |node| outline::parent_path(node))
                    .take_while(|node| numbered(node))
                    .last()
                    .map(str::to_owned)
            })
            .collect::<BTreeSet<_>>();
        let files = roots
            .iter()
            .map(|path| outline::source_file(path))
            .collect::<BTreeSet<_>>();
        let hashes = read_matching(dir, &files.iter().map(String::as_str).collect(), |path| {
            Self::includes(&roots, path)
        })?;
        Ok(Self { roots, hashes })
    }

    fn includes(roots: &BTreeSet<String>, path: &str) -> bool {
        std::iter::successors(Some(path), |node| outline::parent_path(node))
            .any(|node| roots.contains(node))
    }

    pub(super) fn verify(&self, dir: &Path, views: &Files, config: &[u8]) -> io::Result<()> {
        if self.roots.is_empty() {
            return Ok(());
        }
        let current = from_views(dir, views, config, |path| Self::includes(&self.roots, path))?;
        if let Some(file) = self
            .hashes
            .keys()
            .chain(current.keys())
            .find(|file| self.hashes.get(*file) != current.get(*file))
        {
            return Err(changed(file));
        }
        Ok(())
    }
}

/// The selected file contents belong to one candidate. A plan advances only the
/// authored positions, since its earlier steps may have published new links.
#[derive(Clone, Debug, Default)]
pub(crate) struct ReviewedReferences {
    providers: BTreeMap<String, String>,
    sources: BTreeMap<String, String>,
    tag_views: actions::TagRevisions,
    pub(in crate::sync) positions: PositionDependencies,
}

impl ReviewedReferences {
    pub(super) fn observe_source(&mut self, path: &str, revision: &str, provider: &str) {
        let file = actions::source_file(path);
        if numbered(path) {
            self.positions.0.insert(file.clone(), None);
        }
        self.observe_owner(file, revision, Some(provider));
    }

    pub(in crate::sync) fn observe_provider(&mut self, file: &str, provider: &str) {
        self.providers
            .entry(file.to_owned())
            .or_insert_with(|| provider.to_owned());
    }

    pub(in crate::sync) fn observe_owner(
        &mut self,
        file: String,
        revision: &str,
        provider: Option<&str>,
    ) {
        if let Some(provider) = provider {
            self.observe_provider(&file, provider);
        }
        self.sources
            .entry(file)
            .or_insert_with(|| revision.to_owned());
    }

    pub(in crate::sync) fn observe_tags(&mut self, path: &Path, digest: &Option<String>) {
        self.tag_views
            .entry(path.to_owned())
            .or_insert_with(|| digest.clone());
    }

    pub(in crate::sync) fn bind(
        mut self,
        root: &Path,
        candidate: impl Serialize,
    ) -> io::Result<ReviewedCandidate> {
        let mut current = read(root, &self.positions.0.keys().map(String::as_str).collect())?;
        for (file, suffix) in &mut self.positions.0 {
            *suffix = current.remove(file);
        }
        // Named targets already carry their fingerprint. Numbered paths also depend on their parents' order.
        let numbered: BTreeMap<_, _> = self
            .sources
            .iter()
            .filter(|(file, _)| self.positions.0.contains_key(*file))
            .collect();
        let bytes = serde_json::to_vec(&(candidate, numbered))?;
        Ok(ReviewedCandidate {
            content_digest: structure::content_hash(&bytes),
            references: self,
        })
    }

    pub(in crate::sync) fn verify(
        &self,
        root: &Path,
        locked: Option<(&str, &[u8])>,
    ) -> io::Result<()> {
        self.positions.verify(&root.join(ARDENT_DIR), None)?;
        self.verify_values(root, locked)
    }

    pub(in crate::sync) fn verify_heading(
        self,
        project: &Project,
        locked: (&str, &[u8]),
    ) -> io::Result<()> {
        self.verify_values(&project.root, Some(locked))?;
        actions::discovery::verify_providers(project, self.providers)
    }

    fn verify_values(&self, root: &Path, locked: Option<(&str, &[u8])>) -> io::Result<()> {
        let dir = root.join(ARDENT_DIR);
        for (file, revision) in &self.sources {
            let current = match locked {
                Some((local, bytes)) if local == file => structure::content_hash(bytes),
                _ => source_insertion::open_project_file(root, Path::new(file))
                    .and_then(|input| source::content_revision(&input, &|| true))
                    .map_err(|error| {
                        io::Error::new(error.kind(), format!("Cannot recheck {file}. {error}"))
                    })?,
            };
            if current != source_hash(revision) {
                return Err(changed(file));
            }
        }
        for (path, digest) in &self.tag_views {
            files::check_revision(&dir, path, digest.as_deref())?;
        }
        Ok(())
    }

    pub(crate) fn observations(&self) -> impl Iterator<Item = (&str, String)> {
        self.sources.iter().map(|(file, revision)| {
            let observed = match self.positions.0.get(file) {
                Some(suffix) => with_suffix(revision.clone(), suffix.clone()),
                None => source_hash(revision).to_owned(),
            };
            (file.as_str(), observed)
        })
    }
}

fn source_hash(revision: &str) -> &str {
    revision.split_once(':').map_or(revision, |(hash, _)| hash)
}

#[derive(Debug)]
pub(in crate::sync) struct ReviewedCandidate {
    pub(super) content_digest: String,
    pub(in crate::sync) references: ReviewedReferences,
}

impl ReviewedCandidate {
    pub(super) fn approval_digest(&self) -> io::Result<String> {
        let bytes = serde_json::to_vec(&(&self.content_digest, &self.references.positions))?;
        Ok(structure::content_hash(&bytes))
    }
}

/// A missing suffix is significant. The first stored reference creates one.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct PositionDependencies(BTreeMap<String, Option<String>>);

impl PositionDependencies {
    pub(in crate::sync) fn local(file: &str, suffix: Option<String>) -> Self {
        Self(BTreeMap::from([(file.to_owned(), suffix)]))
    }

    pub(crate) fn observe(&mut self, step: Self) -> io::Result<()> {
        for (file, suffix) in step.0 {
            if self.0.get(&file).is_some_and(|seen| seen != &suffix) {
                return Err(changed(&file));
            }
            self.0.insert(file, suffix);
        }
        Ok(())
    }

    pub(in crate::sync) fn verify(
        &self,
        root: &Path,
        local: Option<(&str, Option<&str>)>,
    ) -> io::Result<()> {
        let others = self
            .0
            .keys()
            .map(String::as_str)
            .filter(|key| local.is_none_or(|(file, _)| *key != file))
            .collect();
        let current = read(root, &others)?;
        for (source, expected) in &self.0 {
            let actual = match local {
                Some((file, suffix)) if source == file => suffix,
                _ => current.get(source).map(String::as_str),
            };
            if actual != expected.as_deref() {
                return Err(changed(source));
            }
        }
        Ok(())
    }

    /// Only advance positions checked before the write, using the sync that still holds its lock.
    pub(in crate::sync) fn advance(
        &mut self,
        revisions: &mut BTreeMap<String, String>,
        published: &BTreeMap<String, String>,
    ) {
        for (file, before) in &mut self.0 {
            let after = published.get(file);
            if before.as_ref() == after {
                continue;
            }
            if let Some(revision) = revisions.get_mut(file).filter(|r| r.contains(':')) {
                let base = match before.as_deref() {
                    Some(hash) => revision.strip_suffix(&format!(":{hash}")),
                    None => Some(revision.as_str()),
                };
                if let Some(base) = base {
                    *revision = with_suffix(base.to_owned(), after.cloned());
                }
            }
            *before = after.cloned();
        }
    }
}

fn changed(file: &str) -> io::Error {
    io::Error::other(format!(
        "Source changed. Review references to {file} again."
    ))
}

pub(crate) fn with_suffix(mut revision: String, suffix: Option<String>) -> String {
    if let Some(suffix) = suffix {
        revision.push(':');
        revision.push_str(&suffix);
    }
    revision
}

pub(super) fn positions(
    root: &Path,
    views: &Files,
    definitions: &TagDefinitions,
) -> io::Result<BTreeMap<String, String>> {
    let bytes = read_regular(root, Path::new(config::FILE_NAME))?;
    let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
    let references = config_references::yaml::occurrences(text)?;
    Ok(position_hashes(views, &references, definitions))
}

pub(super) fn position_hashes(
    views: &Files,
    references: &[String],
    definitions: &TagDefinitions,
) -> BTreeMap<String, String> {
    matching_positions(views, references, definitions, |_| true)
}

fn matching_positions(
    views: &Files,
    references: &[String],
    definitions: &TagDefinitions,
    include: impl Fn(&str) -> bool,
) -> BTreeMap<String, String> {
    let mut hashes = BTreeMap::new();
    let fixed_strings = definitions.fixed_string_fields();
    for (view_path, stored) in views {
        let project = super::tags::is_tag_file(view_path).then_some(&fixed_strings);
        for (index, entry) in stored.view.entries.iter().enumerate() {
            entry.visit_node_paths(project, |path| {
                if !numbered(path) || !include(path) {
                    return;
                }
                let digest = hashes
                    .entry(actions::source_file(path))
                    .or_insert_with(blake3::Hasher::new);
                for part in [
                    view_path.as_os_str().as_encoded_bytes(),
                    &(index as u64).to_le_bytes(),
                    entry.id.as_deref().unwrap_or_default().as_bytes(),
                    path.as_bytes(),
                ] {
                    digest.update(&(part.len() as u64).to_le_bytes());
                    digest.update(part);
                }
            });
        }
    }
    for path in references
        .iter()
        .filter(|path| numbered(path) && include(path))
    {
        let digest = hashes
            .entry(actions::source_file(path))
            .or_insert_with(blake3::Hasher::new);
        for part in [config::FILE_NAME.as_bytes(), path.as_bytes()] {
            digest.update(&(part.len() as u64).to_le_bytes());
            digest.update(part);
        }
    }
    hashes
        .into_iter()
        .map(|(file, digest)| (file, digest.finalize().to_hex().to_string()))
        .collect()
}

fn numbered(path: &str) -> bool {
    view::deleted_original_path(path).is_none() && outline::has_numbered_segment(path)
}

#[cfg(test)]
mod tests {
    use super::super::files;
    use super::*;
    use ardent_core::view::ViewFile;

    #[test]
    fn advancing_positions_preserves_source_and_format_through_the_first_and_last_link() {
        let mut positions = PositionDependencies(BTreeMap::from([
            ("linked.md".into(), None),
            ("raw.md".into(), None),
        ]));
        let base = "content:component:markdown:namespace";
        let mut revisions = BTreeMap::<String, String>::from([
            ("linked.md".into(), base.to_owned()),
            ("raw.md".into(), "raw".into()),
            ("unrelated.md".into(), "unchanged:format".into()),
        ]);
        for suffix in ["first", "next"] {
            let published = revisions
                .keys()
                .map(|file| (file.clone(), suffix.to_owned()))
                .collect();
            positions.advance(&mut revisions, &published);
            assert_eq!(revisions["linked.md"], format!("{base}:{suffix}"));
            assert_eq!(revisions["raw.md"], "raw");
            assert_eq!(revisions["unrelated.md"], "unchanged:format");
        }
        positions.advance(&mut revisions, &BTreeMap::new());
        assert_eq!(revisions["linked.md"], base);
    }

    #[test]
    fn swapping_configured_references_to_identical_siblings_changes_their_source_revision() {
        let before: [String; 3] = [
            "a.md#list.1/item.1".into(),
            "b.md#item.1".into(),
            "a.md#list.1/item.2".into(),
        ];
        let after = [before[2].clone(), before[1].clone(), before[0].clone()];
        let original = position_hashes(&Files::new(), &before, &Default::default());
        let moved = position_hashes(&Files::new(), &after, &Default::default());
        assert_ne!(original["a.md"], moved["a.md"]);
        assert_eq!(original["b.md"], moved["b.md"]);
    }

    #[test]
    fn sorting_entries_by_path_after_a_swap_still_changes_the_revision() -> io::Result<()> {
        let hashes = |first, second| -> io::Result<_> {
            let text = format!(
                "schema: 1\nentries:\n- id: {first}\n  anchor: {{path: 'a.md#item.1', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{}}\n- id: {second}\n  anchor: {{path: 'a.md#item.2', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{}}\n"
            );
            let view = ViewFile::from_yaml(&text).map_err(io::Error::other)?;
            Ok(position_hashes(
                &Files::from([(
                    "views/a.md/test.yaml".into(),
                    files::Stored { view, digest: None },
                )]),
                &[],
                &Default::default(),
            ))
        };
        let original = hashes("4k2m9qx7tb", "m3tz8e5kdp")?;
        assert!(original.contains_key("a.md"));
        assert_ne!(original, hashes("m3tz8e5kdp", "4k2m9qx7tb")?);
        Ok(())
    }
}
