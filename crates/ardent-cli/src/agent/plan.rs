mod review;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::sync::Arc;

use ardent_core::actions::{
    ActionId, MoveTarget, PreviewRequest, PropertyAction, PropertyBinding, ReviewedMove,
    ReviewedReplacement,
};
use ardent_core::view;
use ardent_tui::CommittedAgentEdit;
use serde::Deserialize;

use crate::sync::{
    Project, actions,
    views::{EntryMetadata, identity::PositionDependencies},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    steps: Vec<Step>,
}

/// Steps whose property arguments are bound to the declarations shown for approval.
#[derive(Debug)]
pub(super) struct ReviewedPlan {
    steps: Vec<ReviewedStep>,
    tag_revisions: actions::TagRevisions,
    positions: PositionDependencies,
}

#[derive(Debug)]
struct ReviewedStep {
    replacements: Vec<ReviewedReplacement>,
    notes: Vec<String>,
    workspace: Option<actions::WorkspaceReview>,
    target_path: String,
    action: Step,
    replaces_body: bool,
    path: String,
    hash: String,
    deletion_id: Option<String>,
    heading_metadata: Option<EntryMetadata>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    #[serde(deserialize_with = "super::read_reason")]
    reason: String,
    #[serde(default)]
    initialization: Vec<PropertyBinding>,
    scope: Option<String>,
    verb: ActionId,
    target: Target,
    arguments: Vec<String>,
}

#[derive(Default)]
struct ChangedTargets(BTreeMap<String, usize>);

impl ChangedTargets {
    fn record(&mut self, index: usize, paths: impl IntoIterator<Item = String>) {
        self.0.extend(paths.into_iter().map(|path| (path, index)));
    }

    fn includes(&self, since: usize, path: &str) -> bool {
        self.0.get(path).is_some_and(|step| *step >= since)
    }
}

#[derive(Debug, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Target {
    Node { node_path: String },
    Result { step: usize },
}

impl Target {
    fn resolve(&self, completed: &[String]) -> io::Result<String> {
        match self {
            Self::Node { node_path } => Ok(node_path.clone()),
            Self::Result { step } => step
                .checked_sub(1)
                .and_then(|index| completed.get(index))
                .cloned()
                .ok_or_else(|| io::Error::other("prior action did not finish")),
        }
    }
}

impl Step {
    fn target_path(&self, results: &[String], changed: &ChangedTargets) -> io::Result<String> {
        let since = match &self.target {
            Target::Node { .. } => 0,
            Target::Result { step } => *step,
        };
        let path = self.target.resolve(results)?;
        if matches!(self.verb, ActionId::MoveNode) {
            let placement = MoveTarget::parse(&self.arguments)?;
            if changed.includes(0, placement.path()) {
                return Err(io::Error::other(
                    "A prior action changes this move destination. Review the new outline first.",
                ));
            }
        }
        if changed.includes(since, &path) {
            return Err(io::Error::other(
                "A prior action changes this target. Review the new outline first.",
            ));
        }
        Ok(path)
    }

    fn check_moved_paths(&self, path: &str, moves: &[ReviewedMove]) -> io::Result<()> {
        if moves.is_empty() {
            return Ok(());
        }
        let moved = |node: &str| {
            let file = actions::source_file(node);
            moves.iter().any(|m| {
                Path::new(&file).starts_with(&m.from) || Path::new(&file).starts_with(&m.to)
            })
        };
        // A semantic provider consults the workspace graph. Byte overlays cannot relocate its files.
        if self.request().workspace_id()?.is_some() {
            return Err(io::Error::other(
                "Review this workspace action after the preceding file move.",
            ));
        }
        let mut paths = vec![path];
        let destination;
        if self.verb == ActionId::MoveNode {
            destination = MoveTarget::parse(&self.arguments)?;
            paths.push(destination.path());
        }
        let values = self
            .arguments
            .iter()
            .chain(self.initialization.iter().map(|field| &field.value));
        for value in values {
            paths.extend(view::reference_ranges(value).map(|range| &value[range]));
        }
        if let Some(path) = paths.into_iter().find(|p| moved(p)) {
            return Err(io::Error::other(format!(
                "A preceding file move changes {path:?}. Review the new outline first."
            )));
        }
        Ok(())
    }

    fn select_projected(
        &self,
        project: &Project,
        path: &str,
        revision: Option<&str>,
        staged: &mut actions::StagedWorkspace,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(actions::Selection, String)> {
        let file = actions::source_file(path);
        let preview = if self.verb == ActionId::CreateNode {
            staged.sources.get(&file).cloned()
        } else {
            Arc::make_mut(&mut staged.sources).remove(&file)
        };
        project.select_preview(path, revision, active, preview, staged)
    }

    fn request(&self) -> PreviewRequest {
        PreviewRequest {
            verb: self.verb.clone(),
            arguments: self.arguments.clone(),
            initialization: self.initialization.clone(),
            scope: self.scope.clone(),
        }
    }

    fn prepare(
        &self,
        selected: &mut actions::Selection,
        path: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(actions::PreparedEdit, String)> {
        let mut request = self.request();
        let plan_scope = selected.scope_creation(path, &mut request)?;
        let edit = selected
            .preview_action(path, &request, active)?
            .require_complete()?;
        let hash = match (&self.verb, plan_scope) {
            (ActionId::MoveNode, _) => selected.reviewed_digest(path, &request, &edit)?,
            (_, Some(scope)) => format!("{}:{scope}", edit.candidate_digest()),
            _ => edit.candidate_digest(),
        };
        Ok((edit, hash))
    }

    fn bind_property(&mut self, offers: &[PropertyAction], path: &str) -> io::Result<()> {
        let [property, value] = self.arguments.as_mut_slice() else {
            return Err(io::Error::other(
                "set-property requires a property and a value",
            ));
        };
        let mut matching = offers.iter().filter(|offer| {
            offer.node_path == path
                && (offer.property == *property || offer.declaration == *property)
        });
        if let (Some(offer), None) = (matching.next(), matching.next()) {
            property.clone_from(&offer.declaration);
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "Action is unavailable: set-property {property:?} {value:?} on {path:?}"
            )))
        }
    }

    fn sets_content(&self) -> bool {
        matches!(self.verb, ActionId::SetProperty)
            && self
                .arguments
                .first()
                .is_some_and(|p| p == "system.node.content")
    }

    fn verb(&self) -> &str {
        self.verb.as_str()
    }
}

impl Plan {
    pub(super) fn review(
        self,
        project: &Project,
        revisions: &mut BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<ReviewedPlan> {
        if self.steps.is_empty() {
            return Err(io::Error::other("The agent proposed no actions"));
        }
        let mut rewritten = ChangedTargets::default();
        let mut results = Vec::new();
        let mut staged = actions::StagedWorkspace::default();
        let mut tag_revisions = actions::TagRevisions::new();
        let mut positions = PositionDependencies::default();
        let mut reviewed = Vec::with_capacity(self.steps.len());
        let mut moves = Vec::new();
        for (index, mut action) in self.steps.into_iter().enumerate() {
            let path = action.target_path(&results, &rewritten)?;
            action.check_moved_paths(&path, &moves)?;
            let file = actions::source_file(&path);
            expected(revisions, &path)?;
            let (mut selected, disk_revision) =
                action.select_projected(project, &path, None, &mut staged, active)?;
            super::observe(revisions, &file, &disk_revision)?;
            if let Some(id) = action.request().workspace_id()? {
                positions.observe(selected.position_dependencies(None)?)?;
                let review = selected
                    .prepare_workspace(project, &path, id, &action.arguments, &staged, active)
                    .map_err(|error| {
                        io::Error::new(
                            error.kind(),
                            format!("Step {} (@{id} on {path}): {error}", index + 1),
                        )
                    })?;
                let request = &review.request;
                moves.extend_from_slice(&request.edit.moves);
                let result_file = actions::source_file(&request.edit.result_path);
                if result_file != file
                    && let Some(base) = review.base.files.get(&result_file)
                {
                    super::observe(revisions, &result_file, base)?;
                }
                review.stage(&mut selected, &mut staged);
                selected.finish_review()?;
                let result = request.edit.result_path.clone();
                rewritten.record(index, request.displaced());
                results.push(result.clone());
                reviewed.push(ReviewedStep {
                    replacements: request.edit.replacements.clone(),
                    notes: request.edit.notes.clone(),
                    workspace: Some(review),
                    target_path: path,
                    action,
                    replaces_body: false,
                    path: result,
                    hash: String::new(),
                    deletion_id: None,
                    heading_metadata: None,
                });
                continue;
            }
            // Other verbs validate their exact arguments and grants in prepare().
            if matches!(action.verb, ActionId::SetProperty) {
                action.bind_property(&selected.available_properties()?, &path)?;
            }
            let replaces_body = action.sets_content()
                && action
                    .arguments
                    .get_mut(1)
                    .is_some_and(|value| selected.format_agent_contents(value));
            let (mut edit, hash) = action.prepare(&mut selected, &path, active)?;
            if let Some(references) = edit.references() {
                for (file, revision) in references.observations() {
                    // Earlier steps supply staged bytes. Only disk inputs can match a tool observation.
                    if !staged.sources.contains_key(file) && revisions.contains_key(file) {
                        super::observe(revisions, file, &revision)?;
                    }
                }
            }
            positions.observe(selected.position_dependencies(Some(&edit))?)?;
            // The checked offer and its positions now belong to the plan.
            action.scope = None;
            if !active() {
                return Err(io::Error::other("Planning cancelled"));
            }
            if let Some((path, revision)) = edit.tag_dependency(&selected) {
                let first = tag_revisions
                    .entry(path.to_owned())
                    .or_insert_with(|| revision.clone());
                if first != revision {
                    return Err(io::Error::other("The tag view changed during review."));
                }
            }
            let replacements = selected.review_replacements(&edit)?;
            rewritten.record(index, std::mem::take(&mut edit.displaced));
            results.push(edit.path.clone());
            reviewed.push(ReviewedStep {
                replacements,
                notes: edit.review_notes()?,
                workspace: None,
                replaces_body,
                target_path: path,
                action,
                path: edit.path.clone(),
                hash,
                deletion_id: edit.deleted.as_ref().map(|d| d.id.clone()),
                heading_metadata: edit.heading_metadata(),
            });
            staged.stage_source(&mut selected, edit)?;
            selected.finish_review()?;
        }
        Ok(ReviewedPlan {
            steps: reviewed,
            tag_revisions,
            positions,
        })
    }
}

impl ReviewedStep {
    fn structural_edit(
        &self,
        selected: &mut actions::Selection,
        active: &dyn Fn() -> bool,
    ) -> io::Result<actions::PreparedEdit> {
        selected.heading_metadata.clone_from(&self.heading_metadata);
        let (mut edit, hash) = self.action.prepare(selected, &self.target_path, active)?;
        // Subsequent reviewed steps have already staged this deleted address in their tag views.
        if let (Some(deleted), Some(id)) = (&mut edit.deleted, &self.deletion_id) {
            deleted.id.clone_from(id);
        }
        if edit.path != self.path
            || hash != self.hash
            || selected.review_replacements(&edit)? != self.replacements
        {
            return Err(io::Error::other(
                "The proposed edit changed. Review the plan again.",
            ));
        }
        if !active() {
            return Err(io::Error::other("Plan execution cancelled"));
        }
        Ok(edit)
    }

    fn preflight(
        &self,
        project: &Project,
        revisions: &BTreeMap<String, String>,
        tags: &actions::TagRevisions,
        staged: &mut actions::StagedWorkspace,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let path = &self.target_path;
        let revision = expected(revisions, path)?;
        let (mut selected, _) =
            self.action
                .select_projected(project, path, Some(revision), staged, active)?;
        if let Some(review) = &self.workspace {
            review.verify_base(project, &mut selected, staged, active)?;
            review.stage(&mut selected, staged);
            selected.finish_review()?;
        } else {
            let (view, revision) = selected.tag_revision();
            if tags.get(view).is_some_and(|expected| expected != revision) {
                return Err(io::Error::other(
                    "The tag view changed. Review the plan again.",
                ));
            }
            let edit = self.structural_edit(&mut selected, active)?;
            staged.stage_source(&mut selected, edit)?;
            selected.finish_review()?;
        }
        Ok(())
    }
}

impl ReviewedPlan {
    fn preflight(
        &self,
        project: &Project,
        revisions: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let targets: BTreeSet<_> = self
            .steps
            .iter()
            .map(|step| actions::source_file(&step.target_path))
            .collect();
        super::verify_observations(
            project,
            revisions
                .iter()
                .filter(|(file, _)| !targets.contains(*file)),
            active,
        )?;
        // A single structural step performs these checks under its publication lock.
        if matches!(self.steps.as_slice(), [only] if only.workspace.is_none()) {
            return Ok(());
        }
        let mut staged = actions::StagedWorkspace::default();
        for (index, reviewed) in self.steps.iter().enumerate() {
            if !active() {
                return Err(io::Error::other(
                    "Plan execution cancelled before the first write",
                ));
            }
            reviewed
                .preflight(project, revisions, &self.tag_revisions, &mut staged, active)
                .map_err(|e| {
                    io::Error::other(format!(
                        "Step {} (@{}) rejected after 0 completed: {e}. {} other steps skipped.",
                        index + 1,
                        reviewed.action.verb(),
                        self.steps.len() - 1
                    ))
                })?;
        }
        Ok(())
    }

    pub(super) fn execute(
        self,
        project: &Project,
        revisions: BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
        report: &dyn Fn(String, Option<&str>),
    ) -> io::Result<()> {
        let mut results = Vec::<String>::new();
        let mut rewritten = ChangedTargets::default();
        let count = self.steps.len();
        self.preflight(project, &revisions, active)?;
        let mut approved = actions::PlanRevisions {
            sources: revisions,
            tags: self.tag_revisions,
            positions: self.positions,
        };
        for (index, reviewed) in self.steps.into_iter().enumerate() {
            let action = &reviewed.action;
            let number = index + 1;
            let rejected = |e: io::Error| {
                if actions::workspace_publish::may_have_written(&e) {
                    return io::Error::other(format!(
                        "Step {number} stopped during publication after {index} completed. {} later steps skipped.\n{e}",
                        count - number
                    ));
                }
                io::Error::other(format!(
                    "Step {number} rejected after {index} completed: {e}. {} later steps skipped.",
                    count - number
                ))
            };
            if !active() {
                return Err(rejected(io::Error::other("Plan execution cancelled")));
            }
            let target = action.target_path(&results, &rewritten).map_err(rejected)?;
            if target != reviewed.target_path {
                return Err(rejected(io::Error::other(
                    "A preceding result changed. Review the plan again.",
                )));
            }
            let mut result = || {
                let revision = expected(&approved.sources, &target)?;
                let selected = project.select(&target, Some(revision), Some(active))?;
                if let Some(review) = &reviewed.workspace {
                    return selected.commit_workspace(
                        project,
                        &review.request,
                        &mut approved,
                        active,
                    );
                }
                selected.commit_reviewed(project, &mut approved, |selected| {
                    reviewed.structural_edit(selected, active)
                })
            };
            let (changed, new_revision, displaced) = result().map_err(rejected)?;
            if let Some(error) = changed.refresh_error {
                return Err(io::Error::other(CommittedAgentEdit {
                    step: number,
                    node_path: changed.node_path,
                    error,
                }));
            }
            let mut message = format!("Step {number} completed: {}", changed.node_path);
            if let Some(review) = &reviewed.workspace {
                let request = &review.request;
                message.push_str(&format!(
                    "\n{}",
                    actions::workspace_publish::applied_summary(&request.edit)
                ));
                for (path, file) in &request.edit.files {
                    if path != &actions::source_file(&changed.node_path)
                        && let Some(previous) = approved.sources.get_mut(path)
                    {
                        *previous = if previous.contains(':') {
                            project
                                .agent_outline(path, &file.after, active)
                                .map_err(|error| {
                                    io::Error::other(CommittedAgentEdit {
                                        step: number,
                                        node_path: changed.node_path.clone(),
                                        error: format!(
                                            "Could not refresh {path}: {error}\n{}",
                                            actions::workspace_publish::applied_summary(
                                                &request.edit
                                            )
                                        ),
                                    })
                                })?
                                .1
                        } else {
                            ardent_core::structure::content_hash(&file.after)
                        };
                    }
                }
            }
            let moved = matches!(action.verb, ActionId::MoveNode)
                || reviewed.workspace.is_some() && changed.remapped.contains_key(&target);
            if moved {
                message.push_str(&format!(" (revision {new_revision})"));
            }
            report(
                message,
                (moved || matches!(action.verb, ActionId::DeleteNode))
                    .then_some(changed.node_path.as_str()),
            );
            approved
                .sources
                .insert(actions::source_file(&changed.node_path), new_revision);
            rewritten.record(index, displaced);
            results.push(changed.node_path);
        }
        Ok(())
    }
}

fn expected<'a>(revisions: &'a BTreeMap<String, String>, path: &str) -> io::Result<&'a str> {
    revisions
        .get(&actions::source_file(path))
        .map(String::as_str)
        .ok_or_else(|| io::Error::other("the target file was not observed during planning"))
}

#[cfg(test)]
mod tests;
