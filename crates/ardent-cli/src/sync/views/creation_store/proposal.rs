//! Prepare a creation against the same node paths used to publish it.
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::actions::CreationInputs;
use ardent_core::layout::ARDENT_DIR;
use ardent_core::outline;
use ardent_core::tags::{CreationRevision, TagDefinitions};
use ardent_core::view::{AnchorIndex, Reference, ViewFile};

use super::{ReviewedCandidate, ReviewedReferences, StoredInitialization, files};
#[cfg(test)]
use crate::sync::actions::PROPOSED_TARGET_MAPS;
use crate::sync::actions::{CreationAuthorization, PreparedEdit, discovery};
use crate::sync::source_insertion::Insertion;
use crate::sync::views::identity::PositionDependencies;
use crate::sync::views::reference_choices::{CreationChoices, Targets};
use crate::sync::views::{ActionTags, children, reorder::Relocation, transfer::Rewritten};

/// Every creation depends on its project and destination, including when no sidecar is written.
pub(in crate::sync) struct PreparedCreation {
    pub(in crate::sync) rules: CreationRevision,
    config: discovery::ProjectRevision,
    authorization: CreationAuthorization,
    destination: PathBuf,
    before: Option<String>,
    created: CreatedNodes,
    review: ReviewedCandidate,
    pub(in crate::sync) stored: Option<StoredInitialization>,
}

impl PreparedCreation {
    pub(in crate::sync) fn verify_inputs(
        &self,
        root: &Path,
        locked: (&str, &[u8]),
        tags: &ActionTags,
        definitions: &TagDefinitions,
    ) -> io::Result<&CreationAuthorization> {
        let dir = root.join(ARDENT_DIR);
        self.created.check_owners(tags, definitions)?;
        self.review.references.verify(root, Some(locked))?;
        self.config.verify(&dir)?;
        files::check_revision(&dir, &self.destination, self.before.as_deref())?;
        Ok(&self.authorization)
    }

    pub(in crate::sync) fn destination(&self) -> (&Path, &Option<String>) {
        (&self.destination, &self.before)
    }

    pub(in crate::sync) fn references(&self) -> &ReviewedReferences {
        &self.review.references
    }

    pub(in crate::sync) fn into_references(self) -> ReviewedReferences {
        self.review.references
    }

    pub(in crate::sync) fn stored_digest(&self) -> Option<&str> {
        self.stored
            .as_ref()
            .map(|_| self.review.content_digest.as_str())
    }
}

/// A foreign assignment matters only if it can acquire one of these nodes.
struct CreatedNodes {
    paths: BTreeSet<String>,
    fingerprints: BTreeSet<String>,
}

impl CreatedNodes {
    fn from_insertion(insertion: &Insertion) -> Self {
        let prefix = format!("{}/", insertion.path);
        let (paths, fingerprints) = insertion
            .outline
            .nodes
            .iter()
            .filter(|node| node.path == insertion.path || node.path.starts_with(&prefix))
            .map(|node| (node.path.clone(), node.fingerprint.clone()))
            .unzip();
        Self {
            paths,
            fingerprints,
        }
    }

    fn check_owners(&self, tags: &ActionTags, definitions: &TagDefinitions) -> io::Result<()> {
        tags.check_other_files(
            |path| self.paths.contains(path),
            |fp| self.fingerprints.contains(fp),
            definitions,
        )
    }
}

pub(in crate::sync) struct ProposedCreation<'a> {
    created: CreatedNodes,
    insertion: Insertion,
    file: String,
    tags: &'a ActionTags,
    local: Option<Cow<'a, ViewFile>>,
    definitions: Cow<'a, TagDefinitions>,
}

impl<'a> ProposedCreation<'a> {
    pub(in crate::sync) fn new(
        tags: &'a ActionTags,
        mut insertion: Insertion,
        current: &'a TagDefinitions,
        staged: &Rewritten,
    ) -> io::Result<Self> {
        let file = outline::source_file(&insertion.path);
        let moved = &insertion.remapped;
        let mut definitions = Cow::Borrowed(current);
        let mut local = tags.local_view().map(Cow::Borrowed);
        let mut conflicts = Cow::Borrowed(&tags.conflicts);
        if !moved.is_empty() {
            let relocation = Relocation::new(moved, None, current);
            if let Some(view) = &mut local {
                relocation.tags(view.to_mut());
            }
            if !tags.conflicts.is_empty() {
                conflicts = Cow::Owned(
                    tags.conflicts
                        .iter()
                        .map(|path| {
                            outline::remap_path(moved, path).unwrap_or_else(|| path.clone())
                        })
                        .collect(),
                );
            }
            if current.has_project_references()
                && let Some(updated) = staged
                    .relocated_config(&tags.dir, &relocation)?
                    .definitions(&tags.dir, current)?
            {
                definitions = Cow::Owned(updated);
            }
        }
        if definitions.has_required_children() {
            children::compose_document(
                local.as_deref(),
                &mut insertion.outline,
                &definitions,
                &conflicts,
            )?;
        }
        let proposed = Self {
            created: CreatedNodes::from_insertion(&insertion),
            insertion,
            file,
            tags,
            local,
            definitions,
        };
        proposed.check_unassigned(&conflicts)?;
        Ok(proposed)
    }

    /// Existing assignments must not acquire a newly created node or one of its descendants.
    fn check_unassigned(&self, conflicts: &BTreeSet<String>) -> io::Result<()> {
        let CreatedNodes {
            paths,
            fingerprints,
        } = &self.created;
        let outline = &self.insertion.outline;
        let conflict = |path: &str| {
            io::Error::other(format!(
                "A tag entry already targets {path}; resolve it before creating this node"
            ))
        };
        if let Some(path) = conflicts.iter().find(|p| paths.contains(p.as_str())) {
            return Err(conflict(path));
        }
        if let Some(local) = &self.local {
            let index = OnceCell::new();
            for entry in &local.entries {
                let link = &entry.anchor.link;
                if paths.contains(link.path.as_str()) {
                    return Err(conflict(&link.path));
                }
                if fingerprints.contains(link.fingerprint.as_str()) {
                    let mut link = link.clone();
                    if index
                        .get_or_init(|| AnchorIndex::new([(self.file.as_str(), outline)]))
                        .resolve(&mut link)
                        .is_some()
                        && paths.contains(link.path.as_str())
                    {
                        return Err(conflict(&link.path));
                    }
                }
            }
        }
        self.created.check_owners(self.tags, &self.definitions)
    }

    pub(in crate::sync) fn prepare<'src>(
        self,
        inputs: CreationInputs<'_>,
        authorization: CreationAuthorization,
        root: &Path,
        config: discovery::ProjectRevision,
        positions: Option<String>,
        load: impl Fn() -> io::Result<&'src CreationChoices>,
    ) -> io::Result<PreparedEdit> {
        let references = OnceCell::new();
        let catalog = || {
            references
                .get_or_init(|| load().map(|current| ProposedReferences::new(&self, current)))
                .as_ref()
                .map_err(|error| error.to_string())
        };
        let mut observed = ReviewedReferences::default();
        for path in authorization.targets() {
            load()?.observe(path, path, &mut observed)?;
        }
        let stored = inputs
            .bind(
                &self.definitions,
                &self.insertion.outline,
                &self.insertion.path,
                |field, value| {
                    let targets = if field.requires_target_check(value) {
                        // parse_stored already resolved each selected node and checked fixed choices.
                        if self
                            .definitions
                            .declared_property_definition(&field.declaration)
                            .is_some_and(|definition| definition.value_type.target_tag().is_none())
                        {
                            return Ok(());
                        }
                        Some(catalog()?.targets())
                    } else {
                        None
                    };
                    discovery::validate_value(
                        root,
                        field,
                        value,
                        targets,
                        &self.definitions,
                        |_| {},
                    )
                    .map_err(|error| error.to_string())
                },
                |path| catalog()?.resolve(path, &mut observed),
            )
            .map_err(io::Error::other)?;
        let (revision, entries) = stored.into_parts();
        let mut review = observed.bind(&self.tags.dir, &entries)?;
        review
            .references
            .positions
            .observe(PositionDependencies::local(&self.file, positions))?;
        let before = self.tags.disk_revision.clone();
        let stored = if entries.is_empty() {
            None
        } else {
            Some(StoredInitialization::new(
                before.clone(),
                self.local.map(Cow::into_owned).unwrap_or_default(),
                entries,
            )?)
        };
        let creation = PreparedCreation {
            rules: revision,
            authorization,
            created: self.created,
            config,
            destination: self.tags.local.clone(),
            before,
            review,
            stored,
        };
        let Insertion {
            bytes,
            path,
            remapped,
            ..
        } = self.insertion;
        Ok(PreparedEdit {
            heading: None,
            creation: Some(Box::new(creation)),
            bytes,
            path,
            displaced: remapped.keys().cloned().collect(),
            remapped,
            deleted: None,
        })
    }
}

/// A submitted path selects a node in the original project. Only that node can supply its new address.
struct ProposedReferences<'a> {
    proposal: &'a ProposedCreation<'a>,
    current: &'a CreationChoices,
    index: AnchorIndex<'a>,
    targets: OnceCell<Targets>,
}

impl<'a> ProposedReferences<'a> {
    fn new(proposal: &'a ProposedCreation<'a>, current: &'a CreationChoices) -> Self {
        let index = AnchorIndex::new(
            current
                .outlines
                .iter()
                .filter(|(file, _)| **file != proposal.file)
                .map(|(file, outline)| (file.as_str(), outline))
                .chain([(proposal.file.as_str(), &proposal.insertion.outline)]),
        );
        Self {
            proposal,
            current,
            index,
            targets: OnceCell::new(),
        }
    }

    fn resolve(
        &self,
        original: &str,
        observed: &mut ReviewedReferences,
    ) -> Result<Option<Reference>, String> {
        if !self.current.targets.0.contains_key(original) {
            return Ok(None);
        }
        let moved = outline::remap_path(&self.proposal.insertion.remapped, original);
        let selected = self
            .index
            .reference(moved.as_deref().unwrap_or(original))
            .ok_or_else(|| format!("Creation would remove the selected reference @[{original}]"))?;
        self.current
            .observe(original, &selected.path, observed)
            .map_err(|error| error.to_string())?;
        Ok(Some(selected))
    }

    fn targets(&self) -> &Targets {
        self.targets.get_or_init(|| {
            #[cfg(test)]
            PROPOSED_TARGET_MAPS.set(PROPOSED_TARGET_MAPS.get() + 1);
            let proposal = self.proposal;
            let entries = self
                .current
                .assignments
                .iter()
                .filter(|(path, _)| **path != proposal.tags.local)
                .map(|(_, stored)| &stored.view)
                .chain(proposal.local.as_deref())
                .flat_map(|view| &view.entries);
            Targets::from_entries(&self.index, entries, &proposal.definitions)
        })
    }
}

#[cfg(test)]
mod tests;
