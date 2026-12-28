//! Recover node references in project-owned YAML while holding the same lock as view reconciliation.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_core::config::Config;
use ardent_core::outline;
use ardent_core::tags::TagDefinitions;
use ardent_core::view::{AnchorIndex, DeletedSubtree, Reference, Status};
use serde::Deserialize;

use super::{definition_edit, settings};

pub(in crate::sync) mod yaml;

pub(super) fn has_references(config: &Config) -> bool {
    !config.refs.is_empty() || config.tag_definitions.has_project_references()
}

fn metadata(text: &str) -> io::Result<Vec<Reference>> {
    #[derive(Deserialize)]
    struct Metadata {
        #[serde(default)]
        refs: Vec<Reference>,
    }
    ardent_core::yaml::read_project_record::<Metadata>(text)
        .map(|config| config.refs)
        .map_err(io::Error::other)
}

pub(super) fn resolve_text(
    text: &str,
    index: &AnchorIndex<'_>,
    complete: bool,
) -> io::Result<String> {
    resolve_with_stored_refs(text, index, complete, std::iter::empty()).map(|(text, _)| text)
}

fn resolve_with_stored_refs<'a>(
    text: &str,
    index: &AnchorIndex<'_>,
    complete: bool,
    stored: impl Iterator<Item = &'a Reference>,
) -> io::Result<(String, bool)> {
    let saved = saved_references(text, index, complete.then_some(stored), None)?;
    resolve_selected(text, index, complete, &saved, None)
        .map(|(text, recovered, _)| (text, recovered))
}

pub(super) struct SavedReferences {
    paths: BTreeSet<String>,
    previous: BTreeMap<String, Reference>,
}

impl SavedReferences {
    pub(super) fn values(&self) -> impl Iterator<Item = &Reference> {
        self.previous.values()
    }
}

pub(super) fn saved_references<'a>(
    text: &str,
    index: &AnchorIndex<'_>,
    stored: Option<impl Iterator<Item = &'a Reference>>,
    moves: Option<&BTreeMap<String, String>>,
) -> io::Result<SavedReferences> {
    let paths = yaml::paths(text)?;
    let mut previous: BTreeMap<_, _> = metadata(text)?
        .into_iter()
        .map(|reference| (reference.path.clone(), reference))
        .collect();
    // Older projects can already have a selected target's fingerprint in a stored view.
    if previous.is_empty()
        && !paths.is_empty()
        && let Some(stored) = stored
    {
        let mut legacy = BTreeMap::new();
        for reference in stored.filter(|r| r.status == Status::Confirmed) {
            let moved = moves.and_then(|m| outline::remap_path(m, &reference.path));
            let path = moved.as_ref().unwrap_or(&reference.path);
            if !paths.contains(path) || index.node_type(path).is_some() {
                continue;
            }
            legacy
                .entry(path.clone())
                .and_modify(|prior: &mut Option<&Reference>| {
                    if prior.is_some_and(|p| p.fingerprint != reference.fingerprint) {
                        *prior = None;
                    }
                })
                .or_insert(Some(reference));
        }
        for (path, agreed) in legacy {
            if let Some(reference) = agreed
                && index.matching_paths(&reference.fingerprint).take(2).count() == 1
            {
                let mut saved = reference.clone();
                saved.path.clone_from(&path);
                previous.insert(path, saved);
            }
        }
    }
    previous.retain(|path, _| paths.contains(path));
    Ok(SavedReferences { paths, previous })
}

fn resolve_selected(
    text: &str,
    index: &AnchorIndex<'_>,
    complete: bool,
    saved: &SavedReferences,
    destinations: Option<&BTreeSet<String>>,
) -> io::Result<(String, bool, BTreeSet<String>)> {
    let SavedReferences { paths, previous } = saved;
    let mut affected = BTreeMap::new();
    let mut recovers_existing = false;
    let mut replacements = BTreeMap::new();
    let mut refs = BTreeMap::new();
    for path in paths {
        let reference = if let Some(mut reference) = previous.get(path).cloned() {
            if complete {
                index.resolve(&mut reference);
            } else {
                index.resolve_exact(&mut reference);
            }
            reference
        } else if let Some(reference) = index.reference(path) {
            reference
        } else {
            continue;
        };
        if let Some(selected) = destinations {
            if !selected.contains(&reference.path) {
                if let Some(original) = previous.get(path) {
                    refs.entry(path.clone()).or_insert_with(|| original.clone());
                }
                continue;
            }
            if previous.get(path) != Some(&reference) {
                affected.insert(path.clone(), reference.path.clone());
            }
        }
        recovers_existing |= previous.get(path).is_some_and(|saved| *saved != reference);
        if reference.path != *path {
            recovers_existing = true;
            replacements.insert(path.clone(), reference.path.clone());
        }
        refs.entry(reference.path.clone()).or_insert(reference);
    }
    if destinations.is_some() && affected.is_empty() {
        return Ok((text.to_owned(), false, BTreeSet::new()));
    }
    let owners = if affected.is_empty() {
        BTreeSet::new()
    } else {
        yaml::affected_tags(text, &affected)?
    };
    let rewritten = yaml::rewrite(text, &replacements, &refs.into_values().collect::<Vec<_>>())?;
    Ok((rewritten, recovers_existing, owners))
}

pub(in crate::sync) fn remap(
    text: &str,
    paths: &BTreeMap<String, String>,
    deleted: Option<&DeletedSubtree>,
) -> io::Result<String> {
    let authored: BTreeSet<_> = yaml::paths(text)?;
    let replacements: BTreeMap<_, _> = authored
        .iter()
        .filter_map(|path| {
            let new = deleted
                .and_then(|subtree| subtree.address(path))
                .or_else(|| outline::remap_path(paths, path))?;
            Some((path.clone(), new))
        })
        .collect();
    if replacements.is_empty() {
        return Ok(text.to_owned());
    }
    let mut previous: BTreeMap<_, _> = metadata(text)?
        .into_iter()
        .map(|r| (r.path.clone(), r))
        .collect();
    let mut refs = BTreeMap::new();
    for path in authored {
        let reference = if let Some(mut reference) = previous.remove(&path) {
            if !deleted.is_some_and(|subtree| reference.retire(subtree))
                && let Some(new) = replacements.get(&path)
            {
                reference.path.clone_from(new);
            }
            reference
        } else if let Some(reference) = deleted.and_then(|subtree| subtree.reference(&path)) {
            reference
        } else {
            continue;
        };
        refs.insert(reference.path.clone(), reference);
    }
    yaml::rewrite(text, &replacements, &refs.into_values().collect::<Vec<_>>())
}

pub(super) struct Repair {
    pub(super) text: String,
    pub(super) config: Config,
    pub(super) recovers_existing: bool,
}

impl Repair {
    pub(super) fn has_reference_defaults(&self) -> bool {
        self.config
            .tag_definitions
            .default_references()
            .next()
            .is_some()
    }

    pub(super) fn prepare<'a>(
        root: &Path,
        original: &str,
        resolved: &TagDefinitions,
        index: &AnchorIndex<'_>,
        complete: bool,
        stored: impl Iterator<Item = &'a Reference>,
    ) -> io::Result<Option<Self>> {
        let (text, recovers_existing) =
            resolve_with_stored_refs(original, index, complete, stored)?;
        Self::checked(root, original, resolved, text, recovers_existing)
    }

    pub(super) fn heading(
        root: &Path,
        original: &str,
        resolved: &TagDefinitions,
        index: &AnchorIndex<'_>,
        saved: &SavedReferences,
        destinations: &BTreeSet<String>,
        owners: &mut BTreeSet<String>,
    ) -> io::Result<Option<Self>> {
        let (text, recovered, affected) =
            resolve_selected(original, index, true, saved, Some(destinations))?;
        owners.extend(affected);
        Self::checked(root, original, resolved, text, recovered)
    }

    fn checked(
        root: &Path,
        original: &str,
        resolved: &TagDefinitions,
        text: String,
        recovers_existing: bool,
    ) -> io::Result<Option<Self>> {
        if text == original {
            return Ok(None);
        }
        let mut config =
            settings::project(root, &text, settings::Read::Browse).map_err(io::Error::other)?;
        config.tag_definitions.use_format_metadata(resolved);
        Ok(Some(Self {
            text,
            config,
            recovers_existing,
        }))
    }

    pub(super) fn publish(self, root: &Path, original: &str) -> io::Result<(String, Config)> {
        definition_edit::publish(root, original, &self.text, || Ok(()))?;
        Ok((self.text, self.config))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::outline::Outline;

    #[test]
    fn legacy_option_only_follows_an_agreed_view_fingerprint() -> io::Result<()> {
        let config = "schema: 1\ntag-definitions:\n  review:\n    color: '#334455'\n    properties: {next: {type: reference, allowed-values: ['@[old.rs]']}}\n";
        let outline = Outline::build("rust", "new.rs", b"fn unique() {}", &[]);
        let index = AnchorIndex::new([("new.rs", &outline)]);
        let mut saved = index
            .reference("new.rs")
            .ok_or_else(|| io::Error::other("missing file node"))?;
        saved.path = "old.rs".into();
        let (upgraded, recovered) =
            resolve_with_stored_refs(config, &index, true, [&saved].into_iter())?;
        assert!(recovered);
        assert_eq!(yaml::paths(&upgraded)?, BTreeSet::from(["new.rs".into()]));
        assert_eq!(metadata(&upgraded)?[0].fingerprint, saved.fingerprint);
        let other = Reference {
            fingerprint: "eeeeeeeeeeeeeeee".into(),
            ..saved.clone()
        };
        assert_eq!(
            resolve_with_stored_refs(config, &index, true, [&saved, &other].into_iter())?,
            (config.to_owned(), false)
        );
        assert_eq!(resolve_text(config, &index, true)?, config);
        Ok(())
    }
}
