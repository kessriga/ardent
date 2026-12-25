//! Discover and submit source edits against a freshly verified project snapshot.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ardent_core::actions::{
    ActionChoice, ActionPreview, AvailableActions, CreateSignature, Created, InspectedActions,
    PreviewRequest, PropertyAction, SourceActions, WorkspaceActionOffer,
};
use ardent_core::layout::ARDENT_DIR;
use ardent_core::outline::Outline;
use ardent_core::project_tags::TagHost;
use ardent_core::properties::EditTarget;
use ardent_core::structure;
use ardent_core::tags::TagDefinitions;
use ardent_core::view::{DeletedSubtree, ViewFile};
use ardent_format::{CreationOffers, FormatPlugin};

mod choices;
mod deletion;
pub(in crate::sync) mod discovery;
mod edit_structure;
mod heading;
pub(crate) mod lsp;
mod lsp_session;
pub(crate) mod move_worker;
mod placement;
mod preview;
mod properties;
mod relocation;
mod rules;
mod source_edit;
pub(crate) mod workspace;
mod workspace_host;
pub(crate) mod workspace_publish;
mod workspace_receipt;
pub(crate) use properties::{owner_grants, unambiguous};
pub(crate) use source_edit::{inspect_single, prepare_single_edit};
pub(crate) use workspace_host::StagedWorkspace;
pub(crate) use workspace_host::WorkspaceActions;
pub(crate) use workspace_host::WorkspaceRequest;
pub(crate) use workspace_host::WorkspaceReview;
pub(crate) use workspace_host::recover_workspace;
pub(crate) use workspace_receipt::abandon as abandon_workspace_edit;
pub(crate) use workspace_receipt::require_settled as require_workspace_settled;

use super::creation_store::{PreparedCreation, StoredInitialization};
use super::{Project, Report, Run, source, source_insertion, views};
use discovery::ReferenceSources;
pub(in crate::sync) use rules::CreationAuthorization;
use rules::Discovery;
use source_edit::EditSource;

#[cfg(test)]
type HeadingHook = Box<dyn FnOnce() -> io::Result<()>>;

#[cfg(test)]
thread_local! {
    pub(crate) static BEFORE_HEADING_WRITE: std::cell::Cell<Option<HeadingHook>> = const { std::cell::Cell::new(None) };
    pub(crate) static AFTER_HEADING_SCAN: std::cell::Cell<Option<HeadingHook>> = const { std::cell::Cell::new(None) };
    pub(crate) static AFTER_HEADING_SOURCE: std::cell::Cell<Option<HeadingHook>> = const { std::cell::Cell::new(None) };
    pub(crate) static REFERENCE_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static PROPOSED_TARGET_MAPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) struct Selection {
    pub(crate) heading_metadata: Option<views::EntryMetadata>,
    root: PathBuf,
    language_target: Option<lsp::Target>,
    relocation: Vec<Arc<relocation::Relocation>>,
    workspace: WorkspaceActions,
    action_revision: String,
    positions: Option<String>,
    tags: views::ActionTags,
    staged_views: BTreeMap<String, ViewFile>,
    rewritten: Arc<views::transfer::Rewritten>,
    staged_sources: Option<Arc<BTreeMap<String, StagedSource>>>,
    lock: File,
    file: String,
    bytes: Vec<u8>,
    outline: Outline,
    tag_outline: Option<Outline>,
    index: Option<usize>,
    plugin: FormatPlugin,
    creations: Option<CreationOffers>,
    reference_sources: ReferenceSources,
    disabled_actions: BTreeMap<String, BTreeSet<String>>,
    definitions: TagDefinitions,
}

enum CreationOffer<'a> {
    Enabled(&'a CreateSignature),
    Rejected(&'a str),
    Unavailable,
}

enum SourcePreview<'a> {
    Hosted(Option<StagedSource>, &'a StagedWorkspace),
    Workspace(&'a workspace::WorkspaceSnapshot),
    Approved(
        &'a workspace::PreparedWorkspaceEdit,
        &'a views::transfer::ProjectedTags,
    ),
}

impl SourcePreview<'_> {
    fn resolve(
        self,
        project: &Project,
        file: &str,
        disk: Vec<u8>,
        tags: &mut views::ActionTags,
        active: &dyn Fn() -> bool,
    ) -> io::Result<StagedSource> {
        let mut bind =
            |other: &str, original: &[u8], projected: Option<&(Option<String>, ViewFile)>| {
                tags.bind_other(other, projected, || {
                    project
                        .agent_outline(other, original, active)
                        .map(|(outline, _)| outline)
                })
            };
        Ok(match self {
            Self::Hosted(local, staged) => {
                for (other, stage) in staged.sources.iter() {
                    bind(other, &stage.bytes, stage.tags.as_ref())?;
                }
                let mut local = local.unwrap_or(StagedSource {
                    bytes: disk,
                    ..Default::default()
                });
                local.apply_views(file, &staged.rewritten, tags.disk_revision.clone());
                local
            }
            Self::Workspace(snapshot) => {
                for (other, original) in snapshot.overlays() {
                    bind(other, original, snapshot.projected_tags.get(other))?;
                }
                StagedSource {
                    bytes: snapshot.source(file)?.into_owned(),
                    tags: snapshot.projected_tags.get(file).cloned(),
                    ..Default::default()
                }
            }
            Self::Approved(edit, original_tags) => {
                for (other, change) in &edit.files {
                    bind(other, &change.before, original_tags.get(other))?;
                }
                let change = edit
                    .files
                    .get(file)
                    .ok_or_else(|| io::Error::other("Missing approved source"))?;
                StagedSource {
                    bytes: change.before.clone(),
                    tags: original_tags.get(file).cloned(),
                    ..Default::default()
                }
            }
        })
    }
}

#[derive(Clone, Default)]
pub(crate) struct StagedSource {
    pub(crate) bytes: Vec<u8>,
    tags: Option<(Option<String>, ViewFile)>,
    stored: BTreeMap<String, ViewFile>,
}

impl StagedSource {
    fn apply_views(
        &mut self,
        file: &str,
        changes: &views::transfer::Rewritten,
        revision: Option<String>,
    ) {
        if let Some(view) = changes.apply(file, &mut self.stored) {
            let base = self.tags.take().map_or(revision, |(base, _)| base);
            self.tags = Some((base, view.clone()));
        }
    }

    pub(crate) fn project(staged: &mut BTreeMap<String, Self>, file: &str, bytes: Vec<u8>) {
        staged
            .entry(file.to_owned())
            .and_modify(|stage| stage.bytes.clone_from(&bytes))
            .or_insert(Self {
                bytes,
                ..Default::default()
            });
    }
}

pub(crate) struct PreparedEdit {
    pub(super) heading: Option<Box<heading::Heading>>,
    pub(super) creation: Option<Box<PreparedCreation>>,
    pub(crate) bytes: Vec<u8>,
    pub(crate) path: String,
    pub(crate) displaced: BTreeSet<String>,
    pub(crate) deleted: Option<Box<DeletedSubtree>>,
    pub(crate) remapped: BTreeMap<String, String>,
}

/// Only the action that passed the checks under the source lock may supply the staged bytes.
pub(in crate::sync) struct AuthorizedEdit<'a>(Authorization<'a>);

enum Authorization<'a> {
    Source(&'a PreparedEdit),
    Heading(Box<ardent_actions::ValidatedChange<heading::Publication>>),
}

impl AuthorizedEdit<'_> {
    pub(in crate::sync) fn consume(
        self,
        staged: blake3::Hash,
    ) -> io::Result<Option<Box<views::reorder::Effects>>> {
        match self.0 {
            Authorization::Source(edit) if blake3::hash(&edit.bytes) == staged => Ok(None),
            Authorization::Source(_) => Err(io::Error::other("Staged source changed")),
            Authorization::Heading(change) => {
                let publication = change.consume(staged.to_hex().as_str())?;
                Ok(Some(Box::new(publication.effects)))
            }
        }
    }
}

impl PreparedEdit {
    pub(crate) fn heading_metadata(&self) -> Option<views::EntryMetadata> {
        self.heading
            .as_ref()
            .map(|plan| plan.publication().effects.reconciliation.metadata().clone())
    }

    pub(crate) fn is_creation(&self) -> bool {
        self.creation.is_some()
    }

    fn stored(&self) -> Option<&StoredInitialization> {
        self.creation.as_ref()?.stored.as_ref()
    }

    pub(crate) fn references(&self) -> Option<&views::identity::ReviewedReferences> {
        self.heading
            .as_ref()
            .map(|heading| &heading.publication().references)
            .or_else(|| self.creation.as_ref().map(|creation| creation.references()))
    }

    pub(crate) fn tag_dependency<'a>(
        &'a self,
        selection: &'a Selection,
    ) -> Option<(&'a Path, &'a Option<String>)> {
        if let Some(creation) = &self.creation {
            return Some(creation.destination());
        }
        if let Some(heading) = &self.heading {
            return heading
                .publication()
                .effects
                .writes
                .contains_key(&selection.tags.local)
                .then(|| selection.tag_revision());
        }
        (self.deleted.is_some() || !self.remapped.is_empty()).then(|| selection.tag_revision())
    }

    fn authorize_publication(
        &self,
        source: EditSource<'_>,
        reordered: Option<&views::reorder::Receipt>,
    ) -> io::Result<AuthorizedEdit<'_>> {
        let (root, tags, _) = source
            .project_tags
            .ok_or_else(|| io::Error::other("Missing action project"))?;
        if let Some(receipt) = reordered {
            receipt.check_original_files(&root.join(ARDENT_DIR))?;
        }
        if let Some(creation) = &self.creation {
            let current = tags.refresh(source.file)?;
            let authorization = creation.verify_inputs(
                root,
                (source.file, source.bytes),
                &current,
                source.definitions,
            )?;
            authorization.recheck(source, &current)?;
        }
        Ok(AuthorizedEdit(Authorization::Source(self)))
    }

    pub(crate) fn candidate_digest(&self) -> String {
        if let Some(heading) = &self.heading {
            return heading.review().digest().to_owned();
        }
        let mut source = structure::content_hash(&self.bytes);
        if let Some(creation) = &self.creation {
            source.push(':');
            source.push_str(creation.rules.as_str());
        }
        if !self.remapped.is_empty() {
            let mut permutation = Vec::new();
            for (old, new) in &self.remapped {
                for path in [old, new] {
                    permutation.extend_from_slice(&(path.len() as u64).to_le_bytes());
                    permutation.extend_from_slice(path.as_bytes());
                }
            }
            source = format!("{source}:{}", structure::content_hash(&permutation));
        }
        match self
            .creation
            .as_ref()
            .and_then(|creation| creation.stored_digest())
        {
            Some(digest) => format!("{source}:{digest}"),
            None => source,
        }
    }
}

impl Selection {
    pub(crate) fn finish_review(self) -> io::Result<()> {
        // The next step tries the lock immediately. A duplicated descriptor can outlive close.
        self.lock.unlock()
    }

    fn stage(
        &self,
        bytes: Vec<u8>,
        stored: Option<StoredInitialization>,
        relocation: Option<&views::reorder::Relocation<'_>>,
    ) -> StagedSource {
        StagedSource {
            bytes,
            stored: self.staged_views.clone(),
            tags: stored
                .map(|stored| (self.tags.disk_revision.clone(), stored.into_view()))
                .or_else(|| {
                    self.tags.local_view().cloned().map(|mut view| {
                        if let Some(relocation) = relocation {
                            relocation.tags(&mut view);
                        }
                        (self.tags.disk_revision.clone(), view)
                    })
                }),
        }
    }

    pub(crate) fn tag_revision(&self) -> (&Path, &Option<String>) {
        (&self.tags.local, &self.tags.disk_revision)
    }

    fn tag_outline(&self) -> &Outline {
        self.tag_outline.as_ref().unwrap_or(&self.outline)
    }

    fn load_creation_offers(&mut self) -> io::Result<CreationOffers> {
        let Some(index) = self.index else {
            return Ok(CreationOffers::default());
        };
        let CreationOffers {
            signatures,
            mut rejected,
        } = self
            .plugin
            .creation_offers(&self.bytes, index)
            .map_err(io::Error::other)?;
        if signatures.is_empty() && rejected.is_empty() {
            return Ok(CreationOffers::default());
        }
        let node = &self.outline.nodes[index];
        let tags = self.tags.lookup(&self.file, self.tag_outline()).grant_tags(
            node,
            &self.bytes,
            &self.definitions,
        );
        let parent = self
            .definitions
            .creation_parent(&node.type_tag, &tags)
            .map_err(io::Error::other)?;
        rejected.retain(|child, _| parent.permits(child));
        let mut offers = Vec::new();
        for signature in signatures {
            match parent.offer(&signature) {
                Ok(Some(offer)) => offers.push(offer),
                Ok(None) => {}
                Err(error) => {
                    rejected.insert(signature.child_type, error);
                }
            }
        }
        Ok(CreationOffers {
            signatures: offers,
            rejected,
        })
    }

    // Inspection includes disabled choices. Cache only the format and grant decisions.
    fn cached_creation_offers(&mut self) -> io::Result<&CreationOffers> {
        match self.creations {
            Some(ref offers) => Ok(offers),
            None => {
                let offers = self.load_creation_offers()?;
                Ok(self.creations.insert(offers))
            }
        }
    }

    fn creation_offer(&mut self, child: &str) -> io::Result<CreationOffer<'_>> {
        let Some(index) = self.index else {
            return Ok(CreationOffer::Unavailable);
        };
        let disabled = creation_disabled(
            &self.disabled_actions,
            &self.outline.nodes[index].path,
            child,
        );
        let offers = self.cached_creation_offers()?;
        if let Some(reason) = offers.rejected.get(child) {
            return Ok(CreationOffer::Rejected(reason));
        }
        if !disabled
            && let Some(signature) = offers.signatures.iter().find(|s| s.child_type == child)
        {
            return Ok(CreationOffer::Enabled(signature));
        }
        Ok(CreationOffer::Unavailable)
    }
}

/// Recognize source syntax by its canonical namespace or the bundled format that supplies it.
fn bundled_declaration(plugin: &FormatPlugin, id: &str, package: &str, local: &str) -> bool {
    (plugin.namespace == package || plugin.name == package)
        && id.split_once('.') == Some((plugin.namespace.as_str(), local))
}

pub(super) fn action_revision(plugin: &FormatPlugin, hash: &str) -> String {
    structure::namespaced_action_revision(
        hash,
        &plugin.name,
        &plugin.format_hash,
        &plugin.namespace,
    )
}

pub(crate) use ardent_core::outline::source_file;

fn refresh(
    project: &Project,
    file: &str,
    lock: File,
    track_tags: &TagRevisions,
    plan: Option<views::ViewPlan>,
) -> io::Result<Report> {
    super::run_with_lock(
        project,
        Run::Browse { verify: Some(file) },
        Some(lock),
        None,
        track_tags,
        plan,
    )
    .map_err(|error| io::Error::other(error.to_string()))
}

fn tracked(report: &Report, file: &str) -> io::Result<()> {
    match report.files.iter().find(|(path, _)| path == file) {
        Some((_, None)) => Ok(()),
        Some((_, Some(error))) => Err(io::Error::other(error.clone())),
        None => Err(io::Error::other(format!("{file}: source is not tracked"))),
    }
}

pub(super) fn try_project_lock(dir: &Path) -> io::Result<File> {
    let (_, file) =
        super::open_project_lock(dir).map_err(|error| io::Error::other(error.to_string()))?;
    file.try_lock().map_err(|error| match error {
        std::fs::TryLockError::WouldBlock => io::Error::new(
            io::ErrorKind::WouldBlock,
            "Project is busy. Retry after sync.",
        ),
        std::fs::TryLockError::Error(error) => error,
    })?;
    super::settled_edit_lock(dir, file)
}

fn project_lock(dir: &Path, revision: Option<&str>) -> io::Result<File> {
    match revision {
        Some(_) => try_project_lock(dir),
        None => {
            let lock = super::lock(dir).map_err(|error| io::Error::other(error.to_string()))?;
            super::settled_edit_lock(dir, lock)
        }
    }
}

fn creation_disabled(
    restrictions: &BTreeMap<String, BTreeSet<String>>,
    parent: &str,
    child: &str,
) -> bool {
    restrictions
        .get(parent)
        .is_some_and(|keys| keys.contains(&format!("create-node {child}")))
}

pub(crate) type TagRevisions = BTreeMap<PathBuf, Option<String>>;

#[derive(Default)]
pub(crate) struct PlanRevisions {
    pub sources: BTreeMap<String, String>,
    pub tags: TagRevisions,
    pub positions: views::identity::PositionDependencies,
}

fn refresh_after_edit(
    project: &Project,
    file: &str,
    lock: File,
    approved: &mut PlanRevisions,
    heading: Option<Box<views::reorder::Effects>>,
) -> io::Result<Option<String>> {
    let mut report = if let Some(effects) = heading {
        let mut expected = approved.tags.clone();
        effects.guard_refresh(&mut expected);
        let plan = effects.finish_config(&project.root.join(ARDENT_DIR))?;
        let mut report = refresh(project, file, lock, &expected, Some(plan))?;
        report
            .reviewed_tags
            .retain(|path, _| approved.tags.contains_key(path));
        report
    } else {
        refresh(project, file, lock, &approved.tags, None)?
    };
    tracked(&report, file)?;
    for (path, error) in report.files {
        if let Some(error) = error {
            report.errors.push(format!("{path}: {error}"));
        }
    }
    if report.errors.is_empty() {
        approved.tags = report.reviewed_tags;
        approved
            .positions
            .advance(&mut approved.sources, &report.positions);
        Ok(report.positions.remove(file))
    } else {
        Err(io::Error::other(report.errors.join("\n")))
    }
}

impl Project {
    pub(crate) fn agent_outline(
        &self,
        file: &str,
        bytes: &[u8],
        active: &dyn Fn() -> bool,
    ) -> io::Result<(Outline, String)> {
        let (mut plugin, mut definitions, _) = discovery::format(self, file, Some(active))?;
        let mut outline = plugin.outline(file, bytes).map_err(io::Error::other)?;
        let formats = plugin.tag_definitions().map_err(io::Error::other)?;
        super::tag_definitions::extend_document(&mut definitions, &plugin.name, formats, &outline)
            .map_err(io::Error::other)?;
        views::children::document(
            &self.root.join(ARDENT_DIR),
            file,
            None,
            &mut outline,
            &definitions,
            &self
                .browse_conflicts
                .read()
                .unwrap_or_else(|e| e.into_inner()),
        )?;
        let positions = views::identity::suffix(&self.root.join(ARDENT_DIR), file)?;
        let revision = views::identity::with_suffix(
            action_revision(&plugin, &structure::content_hash(bytes)),
            positions,
        );
        Ok((outline, revision))
    }

    pub(crate) fn select(
        &self,
        parent: &str,
        revision: Option<&str>,
        hosted: Option<&dyn Fn() -> bool>,
    ) -> io::Result<Selection> {
        let dir = self.root.join(ARDENT_DIR);
        let lock = if let Some(active) = hosted {
            // Sync can take the lock between approved steps. Recheck the revision after acquiring it.
            super::edit_lock(&dir, active)?
        } else {
            project_lock(&dir, revision)?
        };
        self.select_locked(parent, revision, hosted, lock)
    }

    fn select_browser_action(
        &self,
        node: &str,
        revision: Option<&str>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Selection> {
        let dir = self.root.join(ARDENT_DIR);
        // A preceding action can wake the watcher just before the next key reaches the worker.
        let start = Instant::now();
        let lock = loop {
            if !active() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Preview cancelled",
                ));
            }
            match try_project_lock(&dir) {
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock
                        && start.elapsed() < Duration::from_secs(2) =>
                {
                    ardent_execution::sleep(Duration::from_millis(50))?;
                }
                result => break result?,
            }
        };
        self.select_locked(node, revision, None, lock)
    }

    fn inspect_browser<T>(
        &self,
        path: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
        inspect: impl FnOnce(&mut Selection) -> io::Result<T>,
    ) -> io::Result<T> {
        self.inspect(
            path,
            Some(revision),
            None,
            |dir| super::edit_lock(dir, active).map_err(io::Error::from),
            inspect,
        )
    }

    /// Read authored identities before locking for discovery. A write rechecks its revision under lock.
    fn inspect<T>(
        &self,
        path: &str,
        revision: Option<&str>,
        hosted: Option<&dyn Fn() -> bool>,
        acquire: impl FnOnce(&Path) -> io::Result<File>,
        inspect: impl FnOnce(&mut Selection) -> io::Result<T>,
    ) -> io::Result<T> {
        let dir = self.root.join(ARDENT_DIR);
        let positions = views::identity::suffix(&dir, &source_file(path))?;
        let (mut selection, _) =
            self.select_bytes(path, revision, hosted, acquire(&dir)?, None, positions)?;
        selection.lock.unlock()?;
        inspect(&mut selection)
    }

    fn select_locked(
        &self,
        parent: &str,
        revision: Option<&str>,
        hosted: Option<&dyn Fn() -> bool>,
        lock: File,
    ) -> io::Result<Selection> {
        let positions = views::identity::suffix(&self.root.join(ARDENT_DIR), &source_file(parent))?;
        let (selection, _) = self.select_bytes(parent, revision, hosted, lock, None, positions)?;
        Ok(selection)
    }

    pub(crate) fn select_preview(
        &self,
        path: &str,
        revision: Option<&str>,
        active: &dyn Fn() -> bool,
        preview: Option<StagedSource>,
        staged: &StagedWorkspace,
    ) -> io::Result<(Selection, String)> {
        let dir = self.root.join(ARDENT_DIR);
        let lock = if revision.is_some() {
            super::edit_lock(&dir, active)?
        } else {
            try_project_lock(&dir)?
        };
        let positions = views::identity::suffix(&self.root.join(ARDENT_DIR), &source_file(path))?;
        self.select_bytes(
            path,
            revision,
            Some(active),
            lock,
            Some(SourcePreview::Hosted(preview, staged)),
            positions,
        )
    }

    fn select_bytes(
        &self,
        parent: &str,
        revision: Option<&str>,
        hosted: Option<&dyn Fn() -> bool>,
        lock: File,
        preview: Option<SourcePreview<'_>>,
        positions: Option<String>,
    ) -> io::Result<(Selection, String)> {
        super::creation_store::require_settled(&self.root)?;
        views::reorder::require_settled(&self.root)?;
        let dir = self.root.join(ARDENT_DIR);
        views::backlinks::rebuild_missing(&dir)?;
        self.action_snapshot(parent, revision, hosted, lock, preview, positions)
    }

    fn action_snapshot(
        &self,
        parent: &str,
        revision: Option<&str>,
        hosted: Option<&dyn Fn() -> bool>,
        lock: File,
        preview: Option<SourcePreview<'_>>,
        positions: Option<String>,
    ) -> io::Result<(Selection, String)> {
        let dir = self.root.join(ARDENT_DIR);
        let file = source_file(parent);
        let (mut plugin, mut definitions, reference_sources) =
            discovery::format(self, &file, hosted)?;
        let bytes = match hosted {
            Some(active) => self.outline_source(&file, active)?,
            None => source::read_relative(&self.root, Path::new(&file))?,
        };
        let disk_revision = views::identity::with_suffix(
            action_revision(&plugin, &structure::content_hash(&bytes)),
            positions.clone(),
        );
        if revision.is_some_and(|expected| expected != disk_revision) {
            return Err(io::Error::other(
                "Source changed. Review the action again on the current revision.",
            ));
        }
        let conflicts = self
            .browse_conflicts
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let mut tags = views::ActionTags::load(&dir, &file, conflicts)?
            .with_catalog(reference_sources.catalog.clone());
        let (rewritten, staged_sources) = match &preview {
            Some(SourcePreview::Hosted(_, staged)) => (
                Arc::clone(&staged.rewritten),
                Some(Arc::clone(&staged.sources)),
            ),
            _ => Default::default(),
        };
        let StagedSource {
            bytes,
            tags: staged_tags,
            stored: staged_views,
        } = match preview {
            Some(preview) => {
                preview.resolve(self, &file, bytes, &mut tags, hosted.unwrap_or(&|| true))?
            }
            None => StagedSource {
                bytes,
                ..Default::default()
            },
        };
        let outline = plugin.outline(&file, &bytes).map_err(io::Error::other)?;
        let index = outline.nodes.iter().position(|node| node.path == parent);
        let formats = plugin.tag_definitions().map_err(io::Error::other)?;
        super::tag_definitions::extend_document(&mut definitions, &plugin.name, formats, &outline)
            .map_err(io::Error::other)?;
        #[cfg(test)]
        definitions.extend_format_metadata(self.workspace.declarations.clone());
        if let Some(projected) = rewritten.definitions(&dir, &definitions)? {
            definitions = projected;
        }
        if let Some((base, view)) = staged_tags {
            if base != tags.disk_revision {
                return Err(io::Error::other("The tag view changed during review."));
            }
            tags.stage_local(&file, view, &outline, &definitions)?;
        }
        let tag_outline = tags.compose_local(&outline, &definitions)?;
        let anchors = tag_outline.as_ref().unwrap_or(&outline);
        let disabled_actions = tags.disabled_actions(&file, anchors, &definitions)?;
        let mut selection = Selection {
            heading_metadata: None,
            root: self.root.clone(),
            language_target: None,
            relocation: Vec::new(),
            workspace: self.workspace.clone(),
            action_revision: disk_revision.clone(),
            positions,
            tags,
            staged_views,
            rewritten,
            staged_sources,
            disabled_actions,
            lock,
            file,
            bytes,
            outline,
            tag_outline,
            index,
            plugin,
            creations: None,
            reference_sources,
            definitions,
        };
        if let Some(target) = lsp::Target::for_selection(self, &mut selection) {
            selection
                .workspace
                .registrations
                .extend(target.registrations());
            selection.language_target = Some(target);
        }
        selection.register_relocation(self)?;
        Ok((selection, disk_revision))
    }

    pub(crate) fn set_action_enabled(
        &self,
        target: &EditTarget,
        revision: &str,
        value: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let enabled = value
            .parse::<bool>()
            .map_err(|_| io::Error::other("enabled must be true or false"))?;
        let original = target.original.parse::<bool>().map_err(io::Error::other)?;
        let dir = self.root.join(ARDENT_DIR);
        let lock = super::edit_lock(&dir, active)?;
        let mut selected = self.select_locked(&target.node, Some(revision), None, lock)?;
        let index = selected
            .index
            .ok_or_else(|| io::Error::other("The action's target no longer exists."))?;
        let currently_enabled = selected.offered_action(&target.field, active)?;
        if original != currently_enabled {
            return Err(io::Error::other(
                "Action settings changed. Inspect the action again.",
            ));
        }
        if enabled == original {
            return Ok(());
        }
        views::save_action_enabled(
            &dir,
            &selected.file,
            (selected.tag_outline(), &selected.definitions),
            &selected.outline.nodes[index],
            &target.field,
            enabled,
            active,
        )
    }

    pub(crate) fn discover(
        &self,
        parent: &str,
        revision: Option<&str>,
    ) -> io::Result<Vec<CreateSignature>> {
        let mut selection = self.select(parent, revision, None)?;
        let mut create = selection.load_creation_offers()?.signatures;
        create.retain(|s| !creation_disabled(&selection.disabled_actions, parent, &s.child_type));
        let mut offers = AvailableActions {
            node_path: parent.to_owned(),
            create,
            ..Default::default()
        };
        selection
            .edit_source()
            .explain(Discovery::ChildTypes, &mut offers, &|| true)?;
        Ok(InspectedActions {
            supported: offers,
            disabled: selection.disabled_actions,
        }
        .into_available(parent)
        .create)
    }

    #[cfg(test)]
    pub(crate) fn execute(
        &self,
        parent: &str,
        revision: Option<&str>,
        child_type: &str,
        args: &[String],
    ) -> io::Result<Created> {
        self.select(parent, revision, None)?
            .commit(self, |selected| {
                let request = selected.named_create(parent, child_type, args)?;
                selected
                    .preview_action(parent, &request, &|| true)?
                    .require_complete()
            })
            .map(|(created, _, _)| created)
    }
}

impl Selection {
    pub(crate) fn commit(
        self,
        project: &Project,
        prepare: impl FnOnce(&mut Self) -> io::Result<PreparedEdit>,
    ) -> io::Result<(Created, String, BTreeSet<String>)> {
        self.commit_reviewed(project, &mut PlanRevisions::default(), prepare)
    }

    pub(crate) fn commit_reviewed(
        mut self,
        project: &Project,
        revisions: &mut PlanRevisions,
        prepare: impl FnOnce(&mut Self) -> io::Result<PreparedEdit>,
    ) -> io::Result<(Created, String, BTreeSet<String>)> {
        self.verify_positions(revisions)?;
        if revisions
            .tags
            .get(&self.tags.local)
            .is_some_and(|expected| *expected != self.tags.disk_revision)
        {
            return Err(io::Error::other(
                "The tag view changed. Review the plan again.",
            ));
        }
        let file = Path::new(&self.file).to_owned();
        let target = source_insertion::Target::open(&project.root, &file, &self.bytes)?;
        let mut edit = prepare(&mut self)?;
        let heading = edit.heading.take();
        if let Some(heading) = &heading
            && (heading.review().request().source != structure::content_hash(&edit.bytes)
                || heading.review().request().paths != edit.remapped
                || edit.deleted.is_some())
        {
            return Err(io::Error::other(
                "Staged files differ from the proposed rename",
            ));
        }
        let replacement = (edit.is_creation() || self.bytes != edit.bytes)
            .then(|| target.stage(&edit.bytes))
            .transpose()?;
        let reordered = views::reorder::stage(
            &project.root,
            &self.file,
            &self.bytes,
            &edit.bytes,
            (&edit.remapped, edit.deleted.as_deref()),
            (
                &revisions.tags,
                &self.definitions,
                heading.as_ref().map(|h| &h.publication().effects),
            ),
            (&target, replacement.as_ref()),
        )?;
        let mut pending = None;
        let publish = (|| {
            if let Some(stored) = edit.stored() {
                pending = Some(stored.stage(
                    &project.root,
                    &self.file,
                    &self.bytes,
                    &edit.bytes,
                    reordered.as_ref(),
                )?);
            }
            match replacement {
                Some(staged) => {
                    if let Some(heading) = heading {
                        return staged.publish_project_checked(&target, &self.bytes, || {
                            let change = self.authorize_heading(
                                project,
                                &edit,
                                *heading,
                                reordered.as_ref(),
                            )?;
                            Ok(AuthorizedEdit(Authorization::Heading(Box::new(change))))
                        });
                    }
                    let source = self.edit_source();
                    staged.publish_project_checked(&target, source.bytes, || {
                        edit.authorize_publication(source, reordered.as_ref())
                    })
                }
                None if reordered.is_none() => target.verify(&self.bytes).map(|()| None),
                // The record commits a byte-identical reorder with authored updates.
                None => Ok(None),
            }
        })();
        let prepared_effects = match publish {
            Ok(effects) => effects,
            Err(error) => {
                // Sync needs the receipts if the candidate is still at the destination.
                if error
                    .get_ref()
                    .is_some_and(|cause| cause.is::<source_insertion::RecoveryRequired>())
                {
                    return Err(error);
                }
                if let Some(receipt) = &pending {
                    receipt.discard(&project.root)?;
                }
                if let Some(receipt) = &reordered {
                    receipt.discard(&project.root)?;
                }
                return Err(error);
            }
        };
        let base = action_revision(&self.plugin, &structure::content_hash(&edit.bytes));
        let refreshed = (|| {
            #[cfg(test)]
            if let Some(hook) = AFTER_HEADING_SOURCE.take() {
                hook()?;
            }
            if let Some(receipt) = reordered {
                if let Some(effects) = &prepared_effects {
                    receipt.finish_prepared(&project.root, effects)?;
                } else {
                    receipt.finish(&project.root)?;
                }
                receipt.track(&mut revisions.tags);
            }
            if let Some(receipt) = pending {
                receipt.finish(&project.root).map_err(|error| {
                    io::Error::other(format!(
                        "The source was saved. Run ardent sync to finish the tag entry for {}. {error}",
                        edit.path
                    ))
                })?;
                if let Some(expected) = revisions.tags.get_mut(&self.tags.local) {
                    *expected = Some(receipt.view_after);
                }
            }
            refresh_after_edit(project, &self.file, self.lock, revisions, prepared_effects)
        })();
        let (revision, refresh_error) = match refreshed {
            Ok(suffix) => (views::identity::with_suffix(base, suffix), None),
            Err(error) => (base, Some(error.to_string())),
        };
        Ok((
            Created {
                remapped: edit.remapped,
                node_path: edit.path,
                refresh_error,
            },
            revision,
            edit.displaced,
        ))
    }

    fn verify_positions(&self, revisions: &PlanRevisions) -> io::Result<()> {
        revisions.positions.verify(
            &self.root.join(ARDENT_DIR),
            Some((&self.file, self.positions.as_deref())),
        )
    }
}

impl SourceActions for Project {
    fn semantic_rename(
        &mut self,
        node: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<WorkspaceActionOffer> {
        self.inspect_browser(node, revision, active, |selection| {
            let target = selection.lsp_target()?;
            target.check_rename(active)?;
            target.rename_offer(selection.workspace_grants(active)?)
        })
    }

    fn refactorings(
        &mut self,
        node: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<String>> {
        self.inspect_browser(node, revision, active, |selection| {
            match &selection.language_target {
                Some(target) => target.refactorings(&selection.bytes, active),
                None => Ok(Vec::new()),
            }
        })
    }

    fn project_tags(&self) -> Option<Box<dyn TagHost + Send>> {
        Some(Box::new(self.clone()))
    }
    fn preview(
        &mut self,
        node: &str,
        revision: &str,
        request: &PreviewRequest,
        active: &dyn Fn() -> bool,
    ) -> io::Result<ActionPreview> {
        if let Some(id) = request.workspace_id()? {
            return self.review_workspace_action(node, revision, id, &request.arguments, active);
        }
        self.select_browser_action(node, Some(revision), active)?
            .public_preview(node, request, active)
    }

    fn execute_preview(
        &mut self,
        node: &str,
        revision: &str,
        request: &PreviewRequest,
        digest: &str,
    ) -> io::Result<Created> {
        if let Some(id) = request.workspace_id()? {
            return self.apply_workspace_action(node, revision, id, &request.arguments, digest);
        }
        self.submit_preview(node, revision, request, digest)
    }

    fn available(
        &mut self,
        node: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<AvailableActions> {
        self.inspect_browser(node, revision, active, |selection| {
            selection.listed_actions(node, active)
        })
    }

    fn inspect_actions(
        &mut self,
        node: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<InspectedActions> {
        self.inspect_browser(node, revision, active, |selection| {
            selection.inspected(node, active)
        })
    }

    fn action_choices(
        &mut self,
        node: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(AvailableActions, Vec<ActionChoice>)> {
        self.inspect_browser(node, revision, active, |selection| {
            selection.choices(node, active)
        })
    }

    fn properties(&mut self, node: &str, revision: &str) -> io::Result<Vec<PropertyAction>> {
        self.discover_properties(node, Some(revision))
    }

    fn set_property(
        &mut self,
        node: &str,
        revision: &str,
        property: &str,
        value: &str,
    ) -> io::Result<Created> {
        Ok(self
            .set_property_at(node, Some(revision), property, value)?
            .0)
    }
    fn delete(&mut self, node: &str, revision: &str) -> io::Result<Created> {
        self.delete_at(node, Some(revision), None)
            .map(|result| result.0)
    }

    fn refresh(&mut self, node_path: &str) -> io::Result<()> {
        let file = source_file(node_path);
        let lock = try_project_lock(&self.root.join(ARDENT_DIR))?;
        refresh_after_edit(self, &file, lock, &mut PlanRevisions::default(), None).map(|_| ())
    }

    fn list(&mut self, parent: &str, revision: &str) -> io::Result<Vec<CreateSignature>> {
        self.discover(parent, Some(revision))
    }
}
