use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io;
use std::sync::{Arc, Mutex};

use ardent_core::actions::{
    ActionId, ActionPreview, AuthorizedWorkspaceAction, Created, ReviewedReplacement,
    WorkspaceActionOffer,
};
use ardent_core::layout::ARDENT_DIR;
use ardent_core::structure;
#[cfg(test)]
use ardent_core::tags::FormatTag;
use ardent_core::tags::{ActionVerb, TAG_VIEW};
use ardent_core::view::{AnchorIndex, FieldValue};
use serde::{Deserialize, Serialize};

use ardent_eval::predicates::Invocation;

use super::workspace::{
    self, PreparedWorkspaceEdit, TransferEvidence, WorkspaceRegistration, WorkspaceRevisions,
    WorkspaceSnapshot,
};
use super::{
    PlanRevisions, PreparedEdit, Project, Selection, SourcePreview, StagedSource, TagRevisions,
    action_revision, discovery, refresh_after_edit, source_file, workspace_publish,
    workspace_receipt,
};
use crate::sync::views::transfer::{ProjectedTags, Projection, Rewritten, Transfer};
use crate::sync::views::{self, reorder::Relocation};

#[derive(Default)]
pub(crate) struct StagedWorkspace {
    pub(crate) sources: Arc<BTreeMap<String, StagedSource>>,
    authored: Projection,
    pub(super) rewritten: Arc<Rewritten>,
    unprojected_views: bool,
}

impl StagedWorkspace {
    pub(crate) fn stage_source(
        &mut self,
        selected: &mut Selection,
        edit: PreparedEdit,
    ) -> io::Result<()> {
        selected.staged_sources = None;
        let stored = edit.creation.and_then(|creation| creation.stored);
        self.unprojected_views |=
            stored.is_some() || edit.deleted.is_some() || !edit.remapped.is_empty();
        if let Some(heading) = edit.heading {
            let heading = heading.publication();
            let mut stage = selected.stage(edit.bytes, stored, None);
            stage.apply_views(
                &selected.file,
                &heading.effects.rewritten,
                selected.tags.disk_revision.clone(),
            );
            Arc::make_mut(&mut self.rewritten).extend(&heading.effects.rewritten);
            Arc::make_mut(&mut self.sources).insert(selected.file.clone(), stage);
            return Ok(());
        }
        let relocation = (edit.deleted.is_some() || !edit.remapped.is_empty()).then(|| {
            Relocation::new(
                &edit.remapped,
                edit.deleted.as_deref(),
                &selected.definitions,
            )
        });
        let mut stage = selected.stage(edit.bytes, stored, relocation.as_ref());
        if let Some(relocation) = relocation {
            let dir = selected.root.join(ARDENT_DIR);
            if selected.definitions.has_preconditions() {
                let updates = self.rewritten.reorder(&dir, &relocation)?;
                Arc::make_mut(&mut self.rewritten).extend(&updates);
            } else if selected.definitions.has_project_references() {
                let updates = self.rewritten.relocated_config(&dir, &relocation)?;
                Arc::make_mut(&mut self.rewritten).extend(&updates);
            }
            views::remap_stored(
                &mut stage.stored,
                &selected.root.join(ARDENT_DIR),
                &selected.file,
                discovery::precondition_views(&selected.definitions),
                &edit.remapped,
                edit.deleted.as_deref(),
            )?;
        }
        if self.rewritten.views.contains_key(&selected.file) {
            let views = Arc::make_mut(&mut self.rewritten)
                .views
                .entry(selected.file.clone())
                .or_default();
            views.extend(stage.stored.clone());
            if let Some((_, tags)) = &stage.tags {
                views.insert(TAG_VIEW.into(), tags.clone());
            }
        }
        Arc::make_mut(&mut self.sources).insert(selected.file.clone(), stage);
        Ok(())
    }

    fn views_before_transfer(
        &self,
        project: &Project,
        selected: &Selection,
        snapshot: &WorkspaceSnapshot,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Projection> {
        if self.unprojected_views {
            return Err(io::Error::other(
                "Review this move after the preceding change to saved entries or node paths.",
            ));
        }
        let mut views = self.authored.clone();
        if !snapshot.overlays().is_empty() {
            let outlines = snapshot
                .overlays()
                .iter()
                .map(|(file, bytes)| {
                    let (outline, _) = project.agent_outline(file, bytes, active)?;
                    Ok((file.as_str(), outline))
                })
                .collect::<io::Result<Vec<_>>>()?;
            let index = AnchorIndex::new(outlines.iter().map(|(file, outline)| (*file, outline)));
            // Ordinary edits refresh the surviving anchors before the next approved step.
            let refresh = Transfer::prepare(
                &project.root,
                BTreeMap::new(),
                &selected.definitions,
                &views,
                &index,
            )?;
            views.stage(&refresh);
        }
        Ok(views)
    }

    fn project(&self, snapshot: &mut WorkspaceSnapshot, selection: &Selection) -> io::Result<()> {
        for (file, stage) in self.sources.iter() {
            snapshot.project(file, stage.bytes.clone())?;
            if let Some(tags) = &stage.tags {
                snapshot.projected_tags.insert(file.clone(), tags.clone());
            }
        }
        // The selected source may already contain an earlier step's edits.
        snapshot.project(&selection.file, selection.bytes.clone())?;
        if snapshot.overlays().contains_key(&selection.file)
            && let Some(view) = selection.tags.local_view()
        {
            snapshot.projected_tags.insert(
                selection.file.clone(),
                (selection.tags.disk_revision.clone(), view.clone()),
            );
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
pub(crate) struct WorkspaceActions {
    #[cfg(test)]
    pub(crate) declarations: BTreeMap<String, FormatTag>,
    pub(crate) registrations: Vec<WorkspaceRegistration>,
    preview: Arc<Mutex<Option<(String, WorkspaceRequest)>>>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WorkspaceRequest {
    #[serde(skip)]
    pub(super) transfer: Option<Transfer>,
    pub(crate) edit: PreparedWorkspaceEdit,
    target: String,
    id: String,
    arguments: Vec<String>,
    offer: WorkspaceActionOffer,
    format_revision: String,
}

/// Keep the disk inputs for whole-plan preflight separate from the step's projected inputs.
#[derive(Debug)]
pub(crate) struct WorkspaceReview {
    pub(crate) request: WorkspaceRequest,
    rewritten: Rewritten,
    pub(crate) base: WorkspaceRevisions,
    tag_revision: Option<String>,
}

fn workspace_verb(id: &str) -> ActionVerb {
    if id == "move-node" {
        ActionVerb::MoveNode
    } else {
        ActionVerb::Workspace
    }
}

impl Selection {
    pub(crate) fn review_replacements(
        &self,
        edit: &PreparedEdit,
    ) -> io::Result<Vec<ReviewedReplacement>> {
        let Some(mut replacement) =
            ReviewedReplacement::between(&self.file, None, &self.bytes, &edit.bytes)?
        else {
            return Ok(Vec::new());
        };
        replacement.node = workspace::enclosing_node(&self.outline, &replacement);
        Ok(vec![replacement])
    }

    pub(super) fn workspace_offers(
        &self,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<WorkspaceActionOffer>> {
        let mut offers = self.workspace_grants(active)?;
        for provider in &self.relocation {
            provider.discover(self, &mut offers, active)?;
        }
        Ok(offers)
    }

    pub(super) fn workspace_grants(
        &self,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<WorkspaceActionOffer>> {
        let Some(node) = self.index.map(|index| &self.outline.nodes[index]) else {
            return Ok(Vec::new());
        };
        if self.workspace.registrations.is_empty() {
            return Ok(Vec::new());
        }
        let declarations = self
            .tags
            .lookup(&self.file, self.tag_outline())
            .action_declarations(node, &self.bytes, &self.definitions)?;
        let mut offers = Vec::new();
        for action in &self.workspace.registrations {
            let verb = workspace_verb(&action.id);
            let Some(grant) = declarations.iter().find(|grant| {
                grant.verb == verb && (verb == ActionVerb::MoveNode || grant.target == action.id)
            }) else {
                continue;
            };
            let enabled = self
                .definitions
                .action_call(grant.verb, &grant.target)
                .is_some()
                && action.provider.supports(node, active)
                && self
                    .disabled_actions
                    .get(&node.path)
                    .is_none_or(|keys| !keys.contains(&action.id));
            workspace::check_active(active)?;
            let id = ActionId::try_from(action.id.clone()).map_err(io::Error::other)?;
            if !matches!(id, ActionId::Workspace(_) | ActionId::MoveNode) {
                return Err(io::Error::other(format!("Reserved plugin action ID {id}")));
            }
            offers.push(WorkspaceActionOffer {
                destination_effects: Default::default(),
                id,
                node_path: node.path.clone(),
                granted_by: grant.granted_by.clone(),
                arguments: action.provider.parameters(),
                result: action.provider.result().into(),
                enabled,
            });
        }
        Ok(offers)
    }

    fn registration(&self, id: &str) -> io::Result<&WorkspaceRegistration> {
        let mut matching = self
            .workspace
            .registrations
            .iter()
            .filter(|action| action.id == id);
        match (matching.next(), matching.next()) {
            (Some(action), None) => Ok(action),
            _ => Err(io::Error::other(format!("No unique provider for {id}"))),
        }
    }

    pub(crate) fn prepare_workspace(
        &mut self,
        project: &Project,
        path: &str,
        id: &str,
        arguments: &[String],
        staged: &StagedWorkspace,
        active: &dyn Fn() -> bool,
    ) -> io::Result<WorkspaceReview> {
        let offers = self.workspace_grants(active)?;
        let call = WorkspaceActionOffer::authorize(&offers, id, path, arguments)?;
        self.edit_source()
            .check_call(path, Invocation::workspace(&call), active)?;
        let action = self.registration(id)?;
        let mut snapshot =
            WorkspaceSnapshot::for_resolver(project, action.resolver.as_ref(), active)?;
        let base = snapshot.revisions();
        staged.project(&mut snapshot, self)?;
        if snapshot.files() != &base.files
            && (!action.resolver.supports_projection() || !action.provider.supports_projection())
        {
            return Err(io::Error::other(format!(
                "{id} cannot resolve references on the projected workspace."
            )));
        }
        let node = self
            .index
            .and_then(|index| self.outline.nodes.get(index))
            .ok_or_else(|| io::Error::other("Workspace action needs an outline target"))?;
        let mut edit = snapshot.prepare(action, node, call.values(), active)?;
        let changed = edit
            .files
            .get(&self.file)
            .ok_or_else(|| io::Error::other("The action did not edit its declaration"))?;
        let transfer = if let Some(relocation) = self.relocation.iter().find(|r| r.handles(id)) {
            let paths = relocation.verify(&edit, node, arguments, &edit.transfer)?;
            let mut plugin = self.plugin.clone();
            let outlines = edit
                .files
                .iter()
                .map(|(file, change)| {
                    let outline = plugin
                        .outline(file, &change.after)
                        .map_err(io::Error::other)?;
                    Ok((file.as_str(), outline))
                })
                .collect::<io::Result<Vec<_>>>()?;
            let index = AnchorIndex::new(outlines.iter().map(|(file, outline)| (*file, outline)));
            let views = staged.views_before_transfer(project, self, &snapshot, active)?;
            if let Some(revision) = views.settings_revision() {
                edit.revisions.project_settings = revision;
            }
            let mut transfer =
                Transfer::prepare(&project.root, paths, &self.definitions, &views, &index)?;
            transfer.notes.clone_from(&edit.notes);
            transfer.semantic_digest = edit.semantic_digest.take();
            Some(transfer)
        } else {
            if let Some(revision) = staged.authored.settings_revision() {
                edit.revisions.project_settings = revision;
            }
            let expected_range =
                projected_declaration(&node.range, &self.file, &edit.replacements)?;
            if source_file(&edit.result_path) != self.file
                || !project
                    .agent_outline(&self.file, &changed.after, active)?
                    .0
                    .nodes
                    .iter()
                    .any(|n| {
                        n.path == edit.result_path
                            && n.type_tag == node.type_tag
                            && n.range == expected_range
                    })
            {
                return Err(io::Error::other(
                    "The action did not produce its declared node result",
                ));
            }
            None
        };
        let rewritten = transfer
            .as_ref()
            .map(Rewritten::transfer)
            .transpose()?
            .unwrap_or_default();
        let mut request = WorkspaceRequest {
            transfer,
            edit,
            target: path.into(),
            id: id.into(),
            arguments: arguments.to_vec(),
            offer: call.offer().clone(),
            format_revision: action_revision(&self.plugin, ""),
        };
        request.edit.locate(project, active)?;
        Ok(WorkspaceReview {
            rewritten,
            request,
            base,
            tag_revision: self.tags.disk_revision.clone(),
        })
    }

    pub(crate) fn commit_workspace(
        self,
        project: &Project,
        request: &WorkspaceRequest,
        revisions: &mut PlanRevisions,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(Created, String, BTreeSet<String>)> {
        self.verify_positions(revisions)?;
        let offers = self.workspace_grants(active)?;
        let authorized = WorkspaceActionOffer::authorize(
            &offers,
            &request.id,
            &request.target,
            &request.arguments,
        )?;
        if authorized.offer() != &request.offer {
            return Err(stale());
        }
        let verb = workspace_verb(&request.id);
        let call = self
            .definitions
            .action_call(verb, &request.id)
            .ok_or_else(|| io::Error::other("Missing workspace action call"))?;
        call.execute(verb, || {
            self.publish_workspace(project, request, &authorized, revisions, active)
        })
    }

    fn publish_workspace(
        self,
        project: &Project,
        request: &WorkspaceRequest,
        authorized: &AuthorizedWorkspaceAction<'_>,
        revisions: &mut PlanRevisions,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(Created, String, BTreeSet<String>)> {
        let action = self.registration(&request.id)?;
        let current = WorkspaceSnapshot::for_resolver(project, action.resolver.as_ref(), active)?;
        workspace_publish::verify_revisions(&request.edit.revisions, &current.revisions())?;
        let result_file = source_file(&request.edit.result_path);
        let changed = request.edit.files.get(&result_file).ok_or_else(stale)?;
        if let Some(transfer) = &request.transfer {
            request.verify_transfer(&self, transfer, &request.edit.transfer)?;
            transfer.preflight(&project.root)?
        }
        let base = action_revision(&self.plugin, &structure::content_hash(&changed.after));
        let approval = workspace_receipt::store(&project.root, request)?;
        if let Err(error) = workspace_publish::publish(
            &project.root,
            &request.edit,
            active,
            |progress| approval.checkpoint(progress),
            request.publication_check(project, &self.lock, authorized, active),
        ) {
            if !workspace_publish::may_have_written(&error)
                && let Err(cleanup) = workspace_receipt::clear(&project.root)
            {
                return Err(io::Error::other(format!(
                    "{error}\nCould not clear the pending workspace edit: {cleanup}"
                )));
            }
            return Err(error);
        }
        let refreshed = request
            .finish_authored(project, &mut revisions.tags, &approval, active)
            .and_then(|()| refresh_after_edit(project, &result_file, self.lock, revisions, None));
        let (revision, refresh_error) = match refreshed {
            Ok(suffix) => (views::identity::with_suffix(base, suffix), None),
            Err(error) => (
                base,
                Some(format!(
                    "{}; sync failed: {error}",
                    workspace_publish::applied_summary(&request.edit)
                )),
            ),
        };
        let remapped = request
            .transfer
            .as_ref()
            .map(|t| t.paths.clone())
            .unwrap_or_default();
        let displaced = remapped
            .keys()
            .cloned()
            .chain([request.target.clone()])
            .collect();
        Ok((
            Created {
                remapped,
                node_path: request.edit.result_path.clone(),
                refresh_error,
            },
            revision,
            displaced,
        ))
    }
}

fn stale() -> io::Error {
    io::Error::other("Workspace or permissions changed. Preview the action again.")
}

/// Keep a dependent result bound to the declaration the caller selected, even when earlier ranges shift it.
fn projected_declaration(
    original: &std::ops::Range<usize>,
    file: &str,
    replacements: &[ReviewedReplacement],
) -> io::Result<std::ops::Range<usize>> {
    let mut range = original.clone();
    let mut edited = false;
    for edit in replacements.iter().filter(|edit| edit.file == file) {
        let shift = |offset: usize| {
            offset
                .checked_sub(edit.old.as_bytes().len())
                .and_then(|n| n.checked_add(edit.new.as_bytes().len()))
                .ok_or_else(stale)
        };
        if edit.end <= original.start {
            range.start = shift(range.start)?;
            range.end = shift(range.end)?;
        } else if edit.start >= original.end {
            continue;
        } else if edit.start >= original.start && edit.end <= original.end {
            range.end = shift(range.end)?;
            edited = true;
        } else {
            return Err(io::Error::other(
                "Replacement crosses the selected declaration boundary",
            ));
        }
    }
    if edited {
        Ok(range)
    } else {
        Err(io::Error::other(
            "No replacement in the selected declaration",
        ))
    }
}

impl WorkspaceRequest {
    fn verify_transfer(
        &self,
        current: &Selection,
        transfer: &Transfer,
        evidence: &TransferEvidence,
    ) -> io::Result<()> {
        let provider = current
            .relocation
            .iter()
            .find(|r| r.handles(&self.id))
            .ok_or_else(stale)?;
        let node = current
            .index
            .and_then(|index| current.outline.nodes.get(index))
            .ok_or_else(stale)?;
        if provider.verify(&self.edit, node, &self.arguments, evidence)? != transfer.paths {
            return Err(stale());
        }
        Ok(())
    }
    pub(crate) fn digest(&self) -> io::Result<String> {
        Ok(structure::content_hash(&serde_json::to_vec(&(
            self,
            &self.transfer,
        ))?))
    }

    pub(crate) fn displaced(&self) -> impl Iterator<Item = String> + '_ {
        self.transfer
            .iter()
            .flat_map(|transfer| transfer.paths.keys().cloned())
            .chain([self.target.clone()])
    }
    fn finish_authored(
        &self,
        project: &Project,
        revisions: &mut TagRevisions,
        approval: &workspace_receipt::Approval,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        if let Some(transfer) = &self.transfer {
            transfer.publish(
                &project.root,
                revisions,
                |path| approval.checkpoint_view(path),
                active,
            )?;
        }
        workspace_receipt::clear(&project.root)
    }

    fn publication_check(
        &self,
        project: &Project,
        lock: &File,
        authorized: &AuthorizedWorkspaceAction<'_>,
        active: &dyn Fn() -> bool,
    ) -> impl FnMut(&workspace_publish::PublicationInputs) -> io::Result<()> {
        move |inputs| self.verify_publication(project, lock, authorized, inputs, active)
    }

    fn verify_publication(
        &self,
        project: &Project,
        lock: &File,
        authorized: &AuthorizedWorkspaceAction<'_>,
        inputs: &workspace_publish::PublicationInputs,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let mut current =
            self.authorized_selection(project, lock, &ProjectedTags::new(), active)?;
        let resolver = &current.registration(&self.id)?.resolver;
        let mut snapshot = WorkspaceSnapshot::for_resolver(project, resolver.as_ref(), active)?;
        inputs.verify_snapshot(&snapshot)?;
        snapshot.verify_move_policy(
            &self.edit.moves[inputs.moved..],
            &self.edit.move_directories,
            active,
        )?;
        if inputs.recheck_scope {
            // Recovery resolves the original symbol, even when some reviewed files have reached disk.
            snapshot.restore_move_paths(&self.edit.moves[..inputs.moved])?;
            for (file, change) in &self.edit.files {
                if snapshot.files().get(file) != self.edit.revisions.files.get(file) {
                    snapshot.project(file, change.before.clone())?;
                }
            }
            if self.transfer.is_some() {
                snapshot.include_grant_sources(&self.edit);
            }
            if self.verify_fresh_scope(&current, &snapshot, authorized.values(), active)? {
                // Resolution may have taken time. Recheck revisions and grants at exchange.
                current =
                    self.authorized_selection(project, lock, &ProjectedTags::new(), active)?;
                let resolver = &current.registration(&self.id)?.resolver;
                inputs.verify_snapshot(&WorkspaceSnapshot::for_resolver(
                    project,
                    resolver.as_ref(),
                    active,
                )?)?;
            }
        }
        // The clock governs starting an action. A later exchange or recovery finishes that same action.
        if !inputs.started {
            current.edit_source().check_call(
                &self.target,
                Invocation::workspace(authorized),
                active,
            )?;
        }
        if let Some(transfer) = &self.transfer {
            // Transfer revisions cover all authored views, including destination grants.
            transfer.verify(&project.root, &Projection::default())?;
        }
        Ok(())
    }

    fn verify_recovery(
        &self,
        project: &Project,
        lock: &File,
        authorized: &AuthorizedWorkspaceAction<'_>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let mut expected = self.edit.revisions.clone();
        for (file, change) in &self.edit.files {
            expected
                .files
                .insert(file.clone(), structure::content_hash(&change.after));
        }
        let tags = self.recovery_tags(project, active)?;
        let capture = || {
            let current = self.authorized_selection(project, lock, &tags, active)?;
            let resolver = &current.registration(&self.id)?.resolver;
            let snapshot = WorkspaceSnapshot::for_resolver(project, resolver.as_ref(), active)?;
            // Transfer::publish checks settings against both approved states during a partial remap.
            let mut actual = snapshot.revisions();
            actual
                .project_settings
                .clone_from(&expected.project_settings);
            workspace_publish::verify_revisions(&expected, &actual)?;
            Ok::<_, io::Error>((current, snapshot))
        };
        let (current, mut snapshot) = capture()?;
        for (file, change) in &self.edit.files {
            snapshot.project(file, change.before.clone())?;
        }
        snapshot.projected_tags = tags.clone();
        self.verify_fresh_scope(&current, &snapshot, authorized.values(), active)?;
        capture()?;
        Ok(())
    }

    fn authorize(&self) -> io::Result<AuthorizedWorkspaceAction<'_>> {
        WorkspaceActionOffer::authorize(
            std::slice::from_ref(&self.offer),
            &self.id,
            &self.target,
            &self.arguments,
        )
    }

    fn verify_fresh_scope(
        &self,
        current: &Selection,
        snapshot: &WorkspaceSnapshot,
        arguments: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<bool> {
        let node = current
            .index
            .and_then(|i| current.outline.nodes.get(i))
            .ok_or_else(stale)?;
        let resolver = &current.registration(&self.id)?.resolver;
        let Some(scope) = resolver.fresh_reference_scope(snapshot, node, arguments, active)? else {
            return Ok(false);
        };
        workspace::verify_scope(&self.edit.replacements, &scope.replacements, active)?;
        workspace::verify_moves(&self.edit.moves, &scope.moves)?;
        if let Some(transfer) = &self.transfer {
            self.verify_transfer(current, transfer, &scope.transfer)?;
            if transfer.semantic_digest != scope.semantic_digest {
                return Err(io::Error::other(
                    "Move callers or dependencies changed. Preview the action again.",
                ));
            }
            if transfer.notes != scope.notes {
                return Err(stale());
            }
        }
        Ok(true)
    }

    fn recovery_tags(
        &self,
        project: &Project,
        active: &dyn Fn() -> bool,
    ) -> io::Result<ProjectedTags> {
        let transfer = self.transfer.as_ref().ok_or_else(stale)?;
        let (mut plugin, definitions, _) =
            discovery::format(project, &source_file(&self.target), Some(active))?;
        let outlines = self
            .edit
            .files
            .iter()
            .map(|(file, change)| {
                let outline = plugin
                    .outline(file, &change.before)
                    .map_err(io::Error::other)?;
                Ok((file.as_str(), outline))
            })
            .collect::<io::Result<Vec<_>>>()?;
        let index = AnchorIndex::new(outlines.iter().map(|(file, outline)| (*file, outline)));
        transfer.recovery_tags(&project.root, &definitions, &index, self.edit.files.keys())
    }

    fn authorized_selection(
        &self,
        project: &Project,
        lock: &File,
        tags: &ProjectedTags,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Selection> {
        // A previous write may already have renamed this declaration. Resolve its old identity
        // against the approved source and today's authored grants before writing another file.
        let (current, _) = project.select_bytes(
            &self.target,
            None,
            Some(active),
            lock.try_clone()?,
            Some(SourcePreview::Approved(&self.edit, tags)),
            None,
        )?;
        if action_revision(&current.plugin, "") != self.format_revision
            || !current.workspace_grants(active)?.contains(&self.offer)
        {
            return Err(io::Error::other(format!(
                "The reviewed {} grant on {} changed.",
                self.id, self.target
            )));
        }
        Ok(current)
    }
}

impl WorkspaceReview {
    pub(crate) fn stage(&self, selected: &mut Selection, workspace: &mut StagedWorkspace) {
        if let Some(transfer) = &self.request.transfer {
            workspace.authored.stage(transfer);
            Arc::make_mut(&mut workspace.rewritten).extend(&self.rewritten);
        }
        selected.staged_sources = None;
        let staged = Arc::make_mut(&mut workspace.sources);
        for (file, change) in &self.request.edit.files {
            if file == &selected.file {
                staged.insert(
                    file.clone(),
                    selected.stage(change.after.clone(), None, None),
                );
            } else {
                StagedSource::project(staged, file, change.after.clone());
            }
        }
        if let Some(transfer) = &self.request.transfer {
            for file in self.rewritten.views.keys() {
                if let Some(stage) = staged.get_mut(file) {
                    stage.apply_views(file, &self.rewritten, transfer.original_tags(file));
                }
            }
        }
    }

    pub(crate) fn verify_base(
        &self,
        project: &Project,
        selection: &mut Selection,
        staged: &StagedWorkspace,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let request = &self.request;
        if selection.tags.disk_revision != self.tag_revision
            || action_revision(&selection.plugin, "") != request.format_revision
        {
            return Err(stale());
        }
        let action = selection.registration(&request.id)?;
        if !selection.workspace_grants(active)?.contains(&request.offer) {
            return Err(io::Error::other(format!(
                "The reviewed {} grant on {} changed. Preview the action again.",
                request.id, request.target
            )));
        }
        let mut current =
            WorkspaceSnapshot::for_resolver(project, action.resolver.as_ref(), active)?;
        workspace_publish::verify_revisions(&self.base, &current.revisions())?;
        staged.project(&mut current, selection)?;
        if let Some(transfer) = &request.transfer {
            transfer.verify(
                &project.root,
                &staged.views_before_transfer(project, selection, &current, active)?,
            )?;
        }
        let authorized = request.authorize()?;
        selection.edit_source().check_call(
            &request.target,
            Invocation::workspace(&authorized),
            active,
        )?;
        request.verify_fresh_scope(selection, &current, authorized.values(), active)?;
        Ok(())
    }
}

/// Resume only an authenticated, reader-approved action under the sync caller's project lock.
pub(crate) fn recover_workspace(
    project: &Project,
    lock: &File,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let guidance = |error: io::Error| {
        io::Error::new(
            error.kind(),
            format!(
                "{error}\nIf you approved this edit, run ardent action abandon-workspace-edit to keep the current files and withdraw the remaining writes."
            ),
        )
    };
    let Some((request, approval)) = workspace_receipt::load(&project.root).map_err(guidance)?
    else {
        return Ok(());
    };
    let authorized = request.authorize().map_err(guidance)?;
    let publication = workspace_publish::ApprovedPublication::inspect(
        &project.root,
        &request.edit,
        &approval.progress,
        active,
    )
    .map_err(guidance)?;
    publication
        .finish(
            active,
            |progress| approval.checkpoint(progress),
            request.publication_check(project, lock, &authorized, active),
        )
        .map_err(guidance)?;
    // A view-only recovery has no pending source exchange to trigger the scope check.
    if request
        .transfer
        .as_ref()
        .is_some_and(|t| t.semantic_digest.is_some())
    {
        request
            .verify_recovery(project, lock, &authorized, active)
            .map_err(guidance)?;
    }
    request
        .finish_authored(project, &mut TagRevisions::new(), &approval, active)
        .map_err(guidance)
}

impl Project {
    pub(crate) fn preview_workspace_for_agent(
        &self,
        path: &str,
        revision: &str,
        id: &str,
        arguments: &[String],
        active: &dyn Fn() -> bool,
    ) -> io::Result<ActionPreview> {
        let mut selected = self.select(path, Some(revision), Some(active))?;
        let request = selected
            .prepare_workspace(
                self,
                path,
                id,
                arguments,
                &StagedWorkspace::default(),
                active,
            )?
            .request;
        let digest = request.digest()?;
        Ok(ActionPreview::Complete {
            node_path: request.edit.result_path,
            digest,
            replacements: request.edit.replacements,
            notes: request.edit.notes,
            moves: request.edit.moves,
        })
    }

    pub(crate) fn review_workspace_action(
        &self,
        path: &str,
        revision: &str,
        id: &str,
        arguments: &[String],
        active: &dyn Fn() -> bool,
    ) -> io::Result<ActionPreview> {
        let mut selected = self.select(path, Some(revision), Some(active))?;
        let request = selected
            .prepare_workspace(
                self,
                path,
                id,
                arguments,
                &StagedWorkspace::default(),
                active,
            )?
            .request;
        // An approval belongs to exactly one review, even for identical repeated previews.
        workspace::check_active(active)?;
        let mut nonce = [0; 32];
        getrandom::fill(&mut nonce).map_err(io::Error::other)?;
        let digest = structure::content_hash(&nonce);
        let preview = ActionPreview::Complete {
            node_path: request.edit.result_path.clone(),
            digest: digest.clone(),
            replacements: request.edit.replacements.clone(),
            notes: request.edit.notes.clone(),
            moves: request.edit.moves.clone(),
        };
        *self
            .workspace
            .preview
            .lock()
            .map_err(|_| io::Error::other("Workspace review unavailable"))? =
            Some((digest, request));
        Ok(preview)
    }

    pub(super) fn apply_workspace_action(
        &self,
        path: &str,
        revision: &str,
        id: &str,
        arguments: &[String],
        digest: &str,
    ) -> io::Result<Created> {
        let request = self
            .workspace
            .preview
            .lock()
            .map_err(|_| io::Error::other("Workspace review unavailable"))?
            .take_if(|(token, request)| {
                token == digest
                    && request.target == path
                    && request.id == id
                    && request.arguments == arguments
            })
            .ok_or_else(|| io::Error::other("No matching workspace preview"))?
            .1;
        let selected = self.select(path, Some(revision), None)?;
        selected
            .commit_workspace(self, &request, &mut PlanRevisions::default(), &|| true)
            .map(|(created, _, _)| created)
    }
}
