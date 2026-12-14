mod review;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::sync::Arc;

use ardent_core::actions::{
    ActionId, PreviewRequest, PropertyAction, PropertyBinding, ReviewedMove, ReviewedReplacement,
    SiblingPlacement,
};
use ardent_core::outline;
use ardent_core::project_tags::TagHost;
use ardent_core::view;
use ardent_tui::CommittedAgentEdit;
use serde::Deserialize;

use crate::sync::{Project, actions};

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
}

#[derive(Debug)]
struct ReviewedStep {
    replacements: Vec<ReviewedReplacement>,
    workspace: Option<actions::WorkspaceReview>,
    target_path: String,
    action: Step,
    replaces_body: bool,
    path: String,
    hash: String,
    deletion_id: Option<String>,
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

enum Displaced {
    Paths(BTreeSet<String>),
    Contents(String),
}

#[derive(Default)]
struct ChangedTargets(Vec<(usize, Displaced)>);

impl ChangedTargets {
    fn record(&mut self, index: usize, replaces_body: bool, path: &str, paths: BTreeSet<String>) {
        if replaces_body {
            self.0.push((index, Displaced::Contents(path.to_owned())));
        } else if !paths.is_empty() {
            self.0.push((index, Displaced::Paths(paths)));
        }
    }

    fn includes(&self, since: usize, path: &str) -> bool {
        self.0
            .iter()
            .rev()
            .take_while(|(step, _)| *step >= since)
            .any(|(_, changed)| match changed {
                Displaced::Paths(paths) => paths.contains(path),
                Displaced::Contents(target) => {
                    std::iter::successors(outline::parent_path(path), |p| outline::parent_path(p))
                        .any(|p| p == target)
                }
            })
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
            let placement = SiblingPlacement::parse(&self.arguments)?;
            if changed.includes(0, &placement.sibling) {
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
        if matches!(self.verb, ActionId::Workspace(_)) {
            return Err(io::Error::other(
                "Review this workspace action after the preceding file move.",
            ));
        }
        let mut paths = vec![path];
        let sibling;
        if self.verb == ActionId::MoveNode {
            sibling = SiblingPlacement::parse(&self.arguments)?;
            paths.push(&sibling.sibling);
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
        staged: &mut Arc<BTreeMap<String, actions::StagedSource>>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(actions::Selection, String)> {
        let file = actions::source_file(path);
        let preview = if self.verb == ActionId::CreateNode {
            staged.get(&file).cloned()
        } else {
            Arc::make_mut(staged).remove(&file)
        };
        let (mut selection, disk_revision) =
            project.select_preview(path, revision, active, preview)?;
        if self.verb == ActionId::CreateNode && !staged.is_empty() {
            selection.project_reference_choices(staged);
        }
        Ok((selection, disk_revision))
    }

    fn prepare(
        &self,
        selected: &mut actions::Selection,
        path: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(actions::PreparedEdit, String)> {
        let request = PreviewRequest {
            verb: self.verb.clone(),
            arguments: self.arguments.clone(),
            initialization: self.initialization.clone(),
            scope: self.scope.clone(),
        };
        let edit = selected
            .preview_action(path, &request, active)?
            .require_complete()?;
        let hash = match self.verb {
            ActionId::MoveNode => selected.reviewed_digest(path, &request, &edit)?,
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
        let mut staged = Arc::new(BTreeMap::new());
        let mut tag_revisions = actions::TagRevisions::new();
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
            if let ActionId::Workspace(id) = &action.verb {
                if !action.initialization.is_empty() || action.scope.is_some() {
                    return Err(io::Error::other(
                        "Workspace action does not accept creation properties",
                    ));
                }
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
                review.stage(&mut selected, Arc::make_mut(&mut staged));
                selected.finish_review()?;
                let result = request.edit.result_path.clone();
                rewritten.record(index, false, &path, BTreeSet::from([path.clone()]));
                results.push(result.clone());
                reviewed.push(ReviewedStep {
                    replacements: request.edit.replacements.clone(),
                    workspace: Some(review),
                    target_path: path,
                    action,
                    replaces_body: false,
                    path: result,
                    hash: String::new(),
                    deletion_id: None,
                });
                continue;
            }
            // Other verbs validate their exact arguments and grants in prepare().
            if matches!(action.verb, ActionId::SetProperty) {
                action.bind_property(&selected.available_properties()?, &path)?;
            }
            if let (ActionId::CreateNode, [child, values @ ..]) =
                (&action.verb, action.arguments.as_slice())
                && !values.is_empty()
            {
                if !action.initialization.is_empty() || action.scope.is_some() {
                    return Err(io::Error::other(
                        "Use either positional initialization values or scoped property bindings",
                    ));
                }
                let request = selected.positional_create(&path, child, values, active)?;
                action.arguments = request.arguments;
                action.initialization = request.initialization;
                action.scope = request.scope;
            }
            let replaces_body = action.sets_content() && selected.is_rust_body();
            if replaces_body && let [_, value] = action.arguments.as_mut_slice() {
                selected.format_agent_contents(value);
            }
            let (edit, hash) = action.prepare(&mut selected, &path, active)?;
            if !active() {
                return Err(io::Error::other("Planning cancelled"));
            }
            if edit.stored.is_some() || edit.deleted.is_some() || !edit.remapped.is_empty() {
                let (path, revision) = selected.tag_revision();
                let first = tag_revisions
                    .entry(path.to_owned())
                    .or_insert_with(|| revision.clone());
                if first != revision {
                    return Err(io::Error::other("The tag view changed during review."));
                }
            }
            let replacements = selected.review_replacements(&edit)?;
            let stage = selected.stage(
                edit.bytes,
                edit.stored,
                &edit.remapped,
                edit.deleted.as_deref(),
            );
            rewritten.record(index, replaces_body, &path, edit.displaced);
            results.push(edit.path.clone());
            reviewed.push(ReviewedStep {
                replacements,
                workspace: None,
                replaces_body,
                target_path: path,
                action,
                path: edit.path,
                hash,
                deletion_id: edit.deleted.map(|d| d.id),
            });
            selected.finish_review()?;
            Arc::make_mut(&mut staged).insert(file, stage);
        }
        Ok(ReviewedPlan {
            steps: reviewed,
            tag_revisions,
        })
    }
}

impl ReviewedStep {
    fn structural_edit(
        &self,
        selected: &mut actions::Selection,
        active: &dyn Fn() -> bool,
    ) -> io::Result<actions::PreparedEdit> {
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
        staged: &mut Arc<BTreeMap<String, actions::StagedSource>>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let path = &self.target_path;
        let revision = expected(revisions, path)?;
        let (mut selected, _) =
            self.action
                .select_projected(project, path, Some(revision), staged, active)?;
        if let Some(review) = &self.workspace {
            review.verify_base(project, &selected, staged, active)?;
            review.stage(&mut selected, Arc::make_mut(staged));
            selected.finish_review()?;
        } else {
            let (view, revision) = selected.tag_revision();
            if tags.get(view).is_some_and(|expected| expected != revision) {
                return Err(io::Error::other(
                    "The tag view changed. Review the plan again.",
                ));
            }
            let edit = self.structural_edit(&mut selected, active)?;
            let stage = selected.stage(
                edit.bytes,
                edit.stored,
                &edit.remapped,
                edit.deleted.as_deref(),
            );
            selected.finish_review()?;
            Arc::make_mut(staged).insert(actions::source_file(path), stage);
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
        for (file, revision) in revisions
            .iter()
            .filter(|(file, _)| !targets.contains(*file))
        {
            let current = if file == super::TAG_CATALOG {
                project.catalog(active)?.revision
            } else if revision.contains(':') {
                let bytes = project.outline_source(file, active)?;
                project.agent_outline(file, &bytes, active)?.1
            } else {
                project.readable_revision(file, active)?
            };
            if &current != revision {
                return Err(io::Error::other(format!(
                    "An observed input changed: {file}. Review the plan again."
                )));
            }
        }
        // A single structural step performs these checks under its publication lock.
        if matches!(self.steps.as_slice(), [only] if only.workspace.is_none()) {
            return Ok(());
        }
        let mut staged = Arc::new(BTreeMap::new());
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
        mut revisions: BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
        report: &dyn Fn(String, Option<&str>),
    ) -> io::Result<()> {
        let mut results = Vec::<String>::new();
        let mut rewritten = ChangedTargets::default();
        let count = self.steps.len();
        self.preflight(project, &revisions, active)?;
        let mut tag_revisions = self.tag_revisions;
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
            let revision = expected(&revisions, &target).map_err(rejected)?;
            let mut result = || {
                let selected = project.select(&target, Some(revision), Some(active))?;
                if let Some(review) = &reviewed.workspace {
                    return selected.commit_workspace(
                        project,
                        &review.request,
                        &mut tag_revisions,
                        active,
                    );
                }
                selected.commit_reviewed(project, &mut tag_revisions, |selected| {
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
                    if path != &actions::source_file(&target)
                        && let Some(previous) = revisions.get_mut(path)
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
            if matches!(action.verb, ActionId::MoveNode) {
                message.push_str(&format!(" (revision {new_revision})"));
            }
            report(
                message,
                matches!(action.verb, ActionId::DeleteNode | ActionId::MoveNode)
                    .then_some(changed.node_path.as_str()),
            );
            revisions.insert(actions::source_file(&target), new_revision);
            rewritten.record(index, reviewed.replaces_body, &target, displaced);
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
