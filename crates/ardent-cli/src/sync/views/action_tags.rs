//! Resolve action grants against a single snapshot of project tag assignments.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ardent_core::layout;
use ardent_core::outline::{Node, Outline};
use ardent_core::structure::{self, Structure};
use ardent_core::tags::{ActionDeclaration, TAG_VIEW, TagDefinitions};
use ardent_core::view::{AnchorIndex, Status, ViewFile};
use ardent_format::FormatPlugin;

use super::tags::{assignment, duplicate, is_tag_file};
use super::{files, identity::ReviewedReferences, read_regular, view_path};
use crate::sync::{self, CacheNames, actions::discovery::SourceCatalog};

/// Authored tag sidecars read once under the action request's project lock.
pub(in crate::sync) struct ActionTags {
    pub(super) dir: PathBuf,
    catalog: Option<Rc<SourceCatalog>>,
    pub(in crate::sync) local: PathBuf,
    pub(in crate::sync) disk_revision: Option<String>,
    pub(in crate::sync) conflicts: BTreeSet<String>,
    pub(super) files: BTreeMap<PathBuf, TagFile>,
}

pub(super) struct TagFile {
    pub(super) view: ViewFile,
    revision: Option<String>,
    source: OnceCell<Option<OwnerSource>>,
}

struct OwnerSource {
    outline: Outline,
    disk: Option<(String, String)>,
    provider: Option<String>,
}

impl TagFile {
    pub(super) fn current_outline(
        &self,
        tags: &ActionTags,
        path: &Path,
        definitions: &TagDefinitions,
    ) -> Option<&Outline> {
        self.source
            .get_or_init(|| {
                let mut source = tags.current_tag_source(path)?;
                if definitions.has_required_children() {
                    super::children::compose_document(
                        Some(&self.view),
                        &mut source.outline,
                        definitions,
                        &tags.conflicts,
                    )
                    .ok()?;
                }
                Some(source)
            })
            .as_ref()
            .map(|source| &source.outline)
    }
}

impl ActionTags {
    pub(in crate::sync) fn load(
        dir: &Path,
        file: &str,
        mut conflicts: BTreeSet<String>,
    ) -> io::Result<Self> {
        let local = view_path(file, TAG_VIEW);
        let (files, mut unreadable) =
            files::discover_matching(dir, CacheNames::default(), &mut Vec::new(), is_tag_file)?;
        unreadable.extend(files::pending_endpoints(dir)?);
        if super::blocked(dir, &local, &unreadable) {
            return Err(io::Error::other(
                "The action settings for this file are unavailable.",
            ));
        }
        // Direct actions can run without a browser sync, including after a failed sync.
        let mut seen = HashSet::new();
        for entry in files.values().flat_map(|file| &file.view.entries) {
            let link = &entry.anchor.link;
            if !link.status.is_orphan() && !seen.insert(&link.path) {
                conflicts.insert(link.path.clone());
            }
        }
        Ok(Self {
            dir: dir.into(),
            catalog: None,
            disk_revision: files.get(&local).and_then(|stored| stored.digest.clone()),
            local,
            conflicts,
            files: files
                .into_iter()
                .map(|(path, stored)| {
                    (
                        path,
                        TagFile {
                            view: stored.view,
                            revision: stored.digest,
                            source: OnceCell::new(),
                        },
                    )
                })
                .collect(),
        })
    }

    pub(in crate::sync) fn with_catalog(mut self, catalog: Rc<SourceCatalog>) -> Self {
        self.catalog = Some(catalog);
        self
    }

    pub(in crate::sync) fn observe_assignment(
        &self,
        file: &str,
        observed: &mut ReviewedReferences,
    ) {
        let path = view_path(file, TAG_VIEW);
        let revision = self
            .files
            .get(&path)
            .and_then(|stored| stored.revision.clone());
        observed.observe_tags(&path, &revision);
    }

    pub(in crate::sync) fn refresh(&self, file: &str) -> io::Result<Self> {
        let mut current = Self::load(&self.dir, file, self.conflicts.clone())?;
        current.catalog.clone_from(&self.catalog);
        Ok(current)
    }

    /// Reuse the final view scan to check assignments that appeared after we checked the grants.
    pub(super) fn changed_foreign(&self, current: &files::Files) -> Option<Self> {
        let files = current
            .iter()
            .filter(|(path, stored)| {
                **path != self.local
                    && is_tag_file(path)
                    && self
                        .files
                        .get(*path)
                        .is_none_or(|old| old.revision != stored.digest)
            })
            .map(|(path, stored)| {
                (
                    path.clone(),
                    TagFile {
                        view: stored.view.clone(),
                        revision: stored.digest.clone(),
                        source: OnceCell::new(),
                    },
                )
            })
            .collect::<BTreeMap<_, _>>();
        (!files.is_empty()).then(|| Self {
            dir: self.dir.clone(),
            catalog: self.catalog.clone(),
            local: self.local.clone(),
            disk_revision: self.disk_revision.clone(),
            conflicts: self.conflicts.clone(),
            files,
        })
    }

    pub(in crate::sync) fn observe_owners(&self, observed: &mut ReviewedReferences) {
        for (path, stored) in &self.files {
            if let Some(Some(OwnerSource {
                disk: Some((file, revision)),
                provider,
                ..
            })) = stored.source.get()
            {
                observed.observe_file(file.clone(), revision);
                if let Some(provider) = provider {
                    observed.providers.insert(file.clone(), provider.clone());
                }
                observed.observe_tags(path, &stored.revision);
            }
        }
    }

    fn current_tag_source(&self, tag_file: &Path) -> Option<OwnerSource> {
        let file = tag_file.parent()?.strip_prefix("views").ok()?;
        let name = file.to_str()?.replace(std::path::MAIN_SEPARATOR, "/");
        let owner = match &self.catalog {
            Some(catalog) => Some(catalog.owner(&name)?),
            None => None,
        };
        let bytes = read_regular(self.dir.parent()?, file).ok()?;
        let outline = cached_outline(&self.dir, &name, &bytes, owner)
            .or_else(|| owner?.clone().outline(&name, &bytes).ok())?;
        Some(OwnerSource {
            outline,
            disk: Some((name, structure::content_hash(&bytes))),
            provider: owner.map(|plugin| plugin.revision_hash.clone()),
        })
    }

    /// A partially published file no longer matches its cache. Resolve its grants
    /// against the reviewed outline before matching fingerprints in another file.
    pub(in crate::sync) fn bind_other(
        &mut self,
        file: &str,
        projected: Option<&(Option<String>, ViewFile)>,
        scan: impl FnOnce() -> io::Result<Outline>,
    ) -> io::Result<()> {
        let path = view_path(file, TAG_VIEW);
        if path == self.local {
            return Ok(());
        }
        // A projected outline must be paired with the same step's tag assignments.
        if let Some((base, view)) = projected {
            if self.files.get(&path).and_then(|f| f.revision.as_ref()) != base.as_ref() {
                return Err(io::Error::other("The tag view changed during review."));
            }
            self.files.insert(
                path.clone(),
                TagFile {
                    view: view.clone(),
                    revision: base.clone(),
                    source: OnceCell::new(),
                },
            );
        }
        if let Some(remote) = self.files.get_mut(&path) {
            remote.source = OnceCell::from(Some(OwnerSource {
                outline: scan()?,
                disk: None,
                provider: None,
            }));
        }
        Ok(())
    }

    /// Follow surviving and moved local anchors as sync would after the preceding approved step.
    pub(in crate::sync) fn stage_local(
        &mut self,
        file: &str,
        mut view: ViewFile,
        source: &Outline,
        definitions: &TagDefinitions,
    ) -> io::Result<()> {
        let composed = if definitions.has_required_children() {
            let mut outline = source.clone();
            super::children::compose_document(
                Some(&view),
                &mut outline,
                definitions,
                &self.conflicts,
            )?;
            Some(outline)
        } else {
            None
        };
        let index = AnchorIndex::new([(file, composed.as_ref().unwrap_or(source))]);
        for entry in &mut view.entries {
            let mut link = entry.anchor.link.clone();
            if index.resolve(&mut link).is_some() {
                entry.anchor.link = link;
            }
        }
        self.files.insert(
            self.local.clone(),
            TagFile {
                view,
                revision: self.disk_revision.clone(),
                source: OnceCell::new(),
            },
        );
        Ok(())
    }

    /// Keep plugin indices on the source scan while resolving authored anchors in the composed outline.
    pub(in crate::sync) fn compose_local(
        &self,
        source: &Outline,
        definitions: &TagDefinitions,
    ) -> io::Result<Option<Outline>> {
        if !definitions.has_required_children() {
            return Ok(None);
        }
        let mut outline = source.clone();
        super::children::compose_document(
            self.local_view(),
            &mut outline,
            definitions,
            &self.conflicts,
        )?;
        Ok(Some(outline))
    }

    pub(in crate::sync) fn check_rule_inputs(
        &self,
        outline: &Outline,
        target: &str,
        definitions: &TagDefinitions,
    ) -> io::Result<()> {
        if self.files.keys().all(|path| *path == self.local) {
            return Ok(());
        }
        // An external move can leave the only assignment in the old file until sync.
        let entire_file = outline
            .nodes
            .first()
            .is_some_and(|node| node.path == target);
        let prefix = format!("{target}/");
        let (paths, fingerprints): (HashSet<_>, HashSet<_>) = outline
            .nodes
            .iter()
            .filter(|node| entire_file || node.path == target || node.path.starts_with(&prefix))
            .map(|node| (node.path.as_str(), node.fingerprint.as_str()))
            .unzip();
        self.check_other_files(
            |path| paths.contains(path),
            |fp| fingerprints.contains(fp),
            definitions,
        )
    }

    pub(super) fn check_other_files(
        &self,
        matches_path: impl Fn(&str) -> bool,
        matches_fingerprint: impl Fn(&str) -> bool,
        definitions: &TagDefinitions,
    ) -> io::Result<()> {
        for (other, stored) in self.files.iter().filter(|(path, _)| **path != self.local) {
            let entries = stored
                .view
                .entries
                .iter()
                .filter(|e| e.anchor.link.status != Status::Deleted);
            if let Some(entry) = entries.clone().find(|e| matches_path(&e.anchor.link.path)) {
                return Err(io::Error::other(duplicate(&entry.anchor.link.path)));
            }
            let mut matches = entries
                .filter(|e| matches_fingerprint(&e.anchor.link.fingerprint))
                .peekable();
            if matches.peek().is_none() {
                continue;
            }
            // A missing anchor with the same fingerprint may move onto this node at the next sync.
            let snapshot = stored.current_outline(self, other, definitions);
            if !matches.all(|e| {
                snapshot.is_some_and(|outline| {
                    outline.nodes.iter().any(|n| n.path == e.anchor.link.path)
                })
            }) {
                return Err(io::Error::other(
                    "A tag assignment may have moved to the selected node. Run sync and retry.",
                ));
            }
        }
        Ok(())
    }

    pub(in crate::sync) fn local_view(&self) -> Option<&ViewFile> {
        self.files.get(&self.local).map(|stored| &stored.view)
    }

    pub(in crate::sync) fn lookup<'a>(
        &'a self,
        file: &'a str,
        outline: &'a Outline,
    ) -> ActionTagLookup<'a> {
        ActionTagLookup {
            tags: self,
            file,
            outline,
            index: OnceCell::new(),
        }
    }
}

pub(in crate::sync) struct ActionTagLookup<'a> {
    tags: &'a ActionTags,
    file: &'a str,
    outline: &'a Outline,
    index: OnceCell<AnchorIndex<'a>>,
}

impl ActionTagLookup<'_> {
    pub(in crate::sync) fn action_declarations(
        &self,
        node: &Node,
        source: &[u8],
        definitions: &TagDefinitions,
    ) -> io::Result<Vec<ActionDeclaration>> {
        let tags = self.grant_tags(node, source, definitions);
        definitions
            .action_declarations(&node.type_tag, &tags)
            .map_err(io::Error::other)
    }

    /// During discovery a stale assignment can neither grant actions nor revoke type grants.
    /// Execution checks the assignment strictly before evaluating preconditions.
    pub(in crate::sync) fn grant_tags(
        &self,
        node: &Node,
        source: &[u8],
        definitions: &TagDefinitions,
    ) -> Vec<String> {
        self.assigned(node, source, definitions).unwrap_or_default()
    }

    pub(in crate::sync) fn assigned(
        &self,
        node: &Node,
        source: &[u8],
        definitions: &TagDefinitions,
    ) -> io::Result<Vec<String>> {
        if self.tags.conflicts.contains(&node.path) {
            return Err(io::Error::other(duplicate(&node.path)));
        }
        let Some(local) = self.tags.local_view() else {
            return Ok(Vec::new());
        };
        let tags = exact_assignment(local, node, source, definitions)?;
        if tags.is_empty() {
            return Ok(tags);
        }
        let index = self
            .index
            .get_or_init(|| AnchorIndex::new([(self.file, self.outline)]));
        for entry in &local.entries {
            if entry.anchor.link.path == node.path {
                continue;
            }
            let mut link = entry.anchor.link.clone();
            if index.resolve(&mut link).is_some() && link.path == node.path {
                return Err(io::Error::other(duplicate(&node.path)));
            }
        }
        self.tags.check_other_files(
            |path| path == node.path,
            |fp| fp == node.fingerprint,
            definitions,
        )?;
        Ok(tags)
    }
}

fn cached_outline(
    dir: &Path,
    name: &str,
    bytes: &[u8],
    owner: Option<&FormatPlugin>,
) -> Option<Outline> {
    let cached = read_regular(dir, Path::new(&layout::structure_path(name))).ok()?;
    let state = Structure::from_yaml(std::str::from_utf8(&cached).ok()?).ok()?;
    (owner.is_none_or(|plugin| sync::built_by(&state.stamp, plugin))
        && state.stamp.hash == structure::content_hash(bytes)
        && state.outline.matches_source_path(name))
    .then_some(state.outline)
}

fn exact_assignment(
    tags: &ViewFile,
    node: &Node,
    source: &[u8],
    definitions: &TagDefinitions,
) -> io::Result<Vec<String>> {
    let mut entries = tags
        .entries
        .iter()
        .filter(|entry| entry.anchor.link.path == node.path);
    let Some(entry) = entries.next() else {
        return Ok(Vec::new());
    };
    if entries.next().is_some() {
        return Err(io::Error::other(duplicate(&node.path)));
    }
    let mut anchor = entry.anchor.clone();
    if anchor.has_quote() {
        let bytes = source
            .get(node.range.clone())
            .ok_or_else(|| io::Error::other("tag assignment is outside the selected source"))?;
        anchor.resolve_quote(bytes, &node.path);
    }
    if anchor.link.status != Status::Confirmed || anchor.link.fingerprint != node.fingerprint {
        return Err(io::Error::other(format!(
            "The tag assignment for {} is stale or unconfirmed",
            node.path
        )));
    }
    let assignment =
        assignment(definitions, Some(&node.type_tag), entry).map_err(io::Error::other)?;
    Ok(assignment.tags.into_iter().map(|(id, _)| id).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::config::Config;
    use ardent_core::structure::Stamp;
    use std::{error::Error, fs};

    #[test]
    fn action_grants_require_a_current_unambiguous_assignment_on_the_selected_node()
    -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        let dir = project.path().join(layout::ARDENT_DIR);
        let file = "doc.rs";
        let source = b"impl A {}";
        let outline = Outline::build("rust", file, source, &[]);
        let node = &outline.nodes[0];
        let definitions = Config::from_yaml(
            "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  make: {color: '#110000', actions: [[create-node, rust.fn]]}\n",
        )?
        .tag_definitions;
        let path = dir.join(view_path(file, TAG_VIEW));
        fs::create_dir_all(path.parent().ok_or("missing view directory")?)?;
        let valid = format!(
            "  - anchor: {{path: doc.rs, fingerprint: '{}', status: confirmed, quote: 'impl'}}\n    fields: {{tags: [make]}}\n",
            node.fingerprint
        );
        let write = |entries: &str| fs::write(&path, format!("schema: 1\nentries:\n{entries}"));
        let lookup = || {
            let view = super::super::parse(&fs::read(&path)?)?;
            exact_assignment(&view, node, source, &definitions)
        };
        let unrelated = valid
            .replace("path: doc.rs", "path: other.rs")
            .replace("[make]", "[missing]");
        write(&format!("{valid}{unrelated}"))?;
        assert_eq!(lookup()?, ["make"]);
        for invalid in [
            valid.replace("confirmed", "unconfirmed, was: old.rs"),
            valid.replace("confirmed", "orphan"),
            valid.replace(&node.fingerprint, "0123456789abcdef"),
            valid.replace("quote: 'impl'", "quote: 'absent'"),
            valid.replace("[make]", "[missing]"),
            format!("{valid}{valid}"),
        ] {
            write(&invalid)?;
            assert!(lookup().is_err(), "{invalid}");
        }
        write(&unrelated)?;
        assert!(lookup()?.is_empty());

        write(&valid)?;
        let discover = || {
            ActionTags::load(&dir, file, BTreeSet::new())?
                .lookup(file, &outline)
                .assigned(node, source, &definitions)
        };
        let other = "other.rs";
        let remote = dir.join(view_path(other, TAG_VIEW));
        fs::create_dir_all(remote.parent().ok_or("missing view directory")?)?;
        fs::write(&remote, "unrelated invalid YAML")?;
        assert_eq!(discover()?, ["make"]);
        let snapshot = ActionTags::load(&dir, file, BTreeSet::new())?;
        assert!(ActionTags::load(&dir, other, BTreeSet::new()).is_err());
        assert!(snapshot.local_view().is_some());
        fs::write(&remote, format!("schema: 1\nentries:\n{valid}"))?;
        assert_eq!(
            snapshot
                .lookup(file, &outline)
                .assigned(node, source, &definitions)?,
            ["make"]
        );
        assert!(
            ActionTags::load(&dir, other, BTreeSet::new())?
                .local_view()
                .is_some()
        );
        assert!(discover().is_err());
        fs::write(&remote, format!("schema: 1\nentries:\n{unrelated}"))?;
        assert!(discover().is_err());
        fs::write(project.path().join(other), source)?;
        let cached = dir.join(layout::structure_path(other));
        fs::create_dir_all(cached.parent().ok_or("missing structure directory")?)?;
        let stamp = Stamp {
            size: source.len() as u64,
            mtime: std::time::UNIX_EPOCH,
            hash: structure::content_hash(source),
            format: "rust".into(),
            format_version: "1".into(),
            format_hash: String::new(),
        };
        fs::write(
            cached,
            Structure::new(stamp, Outline::build("rust", other, source, &[])).to_yaml()?,
        )?;
        assert_eq!(discover()?, ["make"]);
        Ok(())
    }
}
