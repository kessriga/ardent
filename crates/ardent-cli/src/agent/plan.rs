mod review;

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use ardent_core::actions::{PreviewRequest, PropertyAction, PropertyBinding, SiblingPlacement};
use ardent_core::outline;
use ardent_core::tags::ActionVerb;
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
    verb: Verb,
    target: Target,
    arguments: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Verb {
    #[serde(alias = "create")]
    CreateNode,
    SetProperty,
    #[serde(alias = "delete")]
    DeleteNode,
    MoveNode,
}

impl From<Verb> for ActionVerb {
    fn from(verb: Verb) -> Self {
        match verb {
            Verb::CreateNode => Self::CreateNode,
            Verb::SetProperty => Self::SetProperty,
            Verb::DeleteNode => Self::DeleteNode,
            Verb::MoveNode => Self::MoveNode,
        }
    }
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
        if matches!(self.verb, Verb::MoveNode) {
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

    fn prepare(
        &self,
        selected: &mut actions::Selection,
        path: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(actions::PreparedEdit, String)> {
        let request = PreviewRequest {
            verb: self.verb.into(),
            arguments: self.arguments.clone(),
            initialization: self.initialization.clone(),
            scope: self.scope.clone(),
        };
        let edit = selected
            .preview_action(path, &request, active)?
            .require_complete()?;
        let hash = match self.verb {
            Verb::MoveNode => selected.reviewed_digest(path, &request, &edit)?,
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
        matches!(self.verb, Verb::SetProperty)
            && self
                .arguments
                .first()
                .is_some_and(|p| p == "system.node.content")
    }

    fn verb(&self) -> &'static str {
        match self.verb {
            Verb::CreateNode => "create-node",
            Verb::SetProperty => "set-property",
            Verb::DeleteNode => "delete-node",
            Verb::MoveNode => "move-node",
        }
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
        let mut staged = BTreeMap::new();
        let mut tag_revisions = actions::TagRevisions::new();
        let mut reviewed = Vec::with_capacity(self.steps.len());
        for (index, mut action) in self.steps.into_iter().enumerate() {
            let path = action.target_path(&results, &rewritten)?;
            let file = actions::source_file(&path);
            expected(revisions, &path)?;
            let (mut selected, disk_revision) =
                project.select_preview(&path, active, staged.remove(&file))?;
            super::observe(revisions, &file, &disk_revision)?;
            // Other verbs validate their exact arguments and grants in prepare().
            if matches!(action.verb, Verb::SetProperty) {
                action.bind_property(&selected.available_properties()?, &path)?;
            }
            if let (Verb::CreateNode, [child, values @ ..]) =
                (action.verb, action.arguments.as_slice())
                && !values.is_empty()
            {
                if !action.initialization.is_empty() || action.scope.is_some() {
                    return Err(io::Error::other(
                        "Use either positional initialization values or scoped property bindings",
                    ));
                }
                let request = selected.positional_create(&path, child, values)?;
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
            let stage = selected.stage(
                edit.bytes,
                edit.stored,
                &edit.remapped,
                edit.deleted.as_deref(),
            );
            rewritten.record(index, replaces_body, &path, edit.displaced);
            results.push(edit.path.clone());
            reviewed.push(ReviewedStep {
                replaces_body,
                target_path: path,
                action,
                path: edit.path,
                hash,
                deletion_id: edit.deleted.map(|d| d.id),
            });
            staged.insert(file, stage);
        }
        Ok(ReviewedPlan {
            steps: reviewed,
            tag_revisions,
        })
    }
}

impl ReviewedPlan {
    pub(super) fn execute(
        self,
        project: &Project,
        mut revisions: BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
        report: &dyn Fn(String, Option<&str>),
    ) -> io::Result<()> {
        let mut results = Vec::<String>::new();
        let mut rewritten = ChangedTargets::default();
        let mut tag_revisions = self.tag_revisions;
        for (index, reviewed) in self.steps.into_iter().enumerate() {
            let action = reviewed.action;
            let number = index + 1;
            let rejected = |e: io::Error| {
                io::Error::other(format!(
                    "Step {number} rejected after {index} completed: {e}"
                ))
            };
            if !active() {
                return Err(rejected(io::Error::other("Plan execution cancelled")));
            }
            let target = action.target_path(&results, &rewritten).map_err(rejected)?;
            let revision = expected(&revisions, &target).map_err(rejected)?;
            let mut result = || {
                let selected = project.select(&target, Some(revision), Some(active))?;
                selected.commit_reviewed(project, &mut tag_revisions, |selected| {
                    let (mut edit, hash) = action.prepare(selected, &target, active)?;
                    // Subsequent reviewed steps have already staged this deleted address in their tag views.
                    if let (Some(deleted), Some(id)) = (&mut edit.deleted, &reviewed.deletion_id) {
                        deleted.id.clone_from(id);
                    }
                    if edit.path != reviewed.path || hash != reviewed.hash {
                        return Err(io::Error::other(
                            "The proposed edit changed. Review the plan again.",
                        ));
                    }
                    if !active() {
                        return Err(io::Error::other("Plan execution cancelled"));
                    }
                    Ok(edit)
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
            if matches!(action.verb, Verb::MoveNode) {
                message.push_str(&format!(" (revision {new_revision})"));
            }
            report(
                message,
                matches!(action.verb, Verb::DeleteNode | Verb::MoveNode)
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
