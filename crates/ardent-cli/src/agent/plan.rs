use std::collections::{BTreeMap, BTreeSet};
use std::io;

use ardent_core::actions::{ArgumentEditor, AvailableActions, NodeAction};
use ardent_core::outline;
use ardent_core::structure;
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
pub(super) struct ReviewedPlan(Vec<ReviewedStep>);

#[derive(Debug)]
struct ReviewedStep {
    action: Step,
    path: String,
    hash: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    verb: Verb,
    target: Target,
    arguments: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Verb {
    #[serde(alias = "create")]
    CreateNode,
    SetProperty,
    #[serde(alias = "edit-contents")]
    SetContents,
    #[serde(alias = "delete")]
    DeleteNode,
}

enum Displaced {
    Paths(BTreeSet<String>),
    Contents(String),
}

#[derive(Default)]
struct ChangedTargets(Vec<(usize, Displaced)>);

impl ChangedTargets {
    fn record(&mut self, index: usize, verb: Verb, path: &str, paths: BTreeSet<String>) {
        if matches!(verb, Verb::SetContents) {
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
    ) -> io::Result<actions::PreparedEdit> {
        match (self.verb, self.arguments.as_slice()) {
            (Verb::DeleteNode, []) => selected.prepare_delete(),
            (Verb::CreateNode, [child, args @ ..]) => selected.prepare_create(path, child, args),
            (Verb::SetProperty, [key, value]) => {
                let (_, local) = key
                    .rsplit_once('.')
                    .ok_or_else(|| io::Error::other("missing qualified property declaration"))?;
                selected.prepare_property(path, local, value, Some((key, active)))
            }
            (Verb::SetContents, [value]) => {
                selected.prepare_contents(NodeAction::SetContents, value, None)
            }
            _ => Err(io::Error::other("invalid action arguments")),
        }
    }

    fn bind_offer(&mut self, available: &AvailableActions, path: &str) -> io::Result<()> {
        let permitted = match (self.verb, self.arguments.as_mut_slice()) {
            (Verb::DeleteNode, []) => available.delete.as_deref() == Some(path),
            (Verb::CreateNode, [child, args @ ..]) => available
                .create
                .iter()
                .any(|s| s.child_type == *child && s.accepts(args)),
            (Verb::SetProperty, [property, _]) => {
                let mut matching = available.set_property.iter().filter(|offer| {
                    offer.node_path == path
                        && (offer.property == *property || offer.declaration == *property)
                });
                if let (Some(offer), None) = (matching.next(), matching.next()) {
                    property.clone_from(&offer.declaration);
                    true
                } else {
                    false
                }
            }
            (Verb::SetContents, [value]) => {
                let offer = available
                    .node_edits
                    .iter()
                    .find(|p| p.node_path == path && p.action == NodeAction::SetContents);
                if offer.is_some_and(|p| p.editor == ArgumentEditor::SingleLine)
                    && value.contains(['\r', '\n'])
                {
                    return Err(io::Error::other("this action requires one line of text"));
                }
                offer.is_some()
            }
            _ => false,
        };
        if !permitted {
            return Err(io::Error::other(format!(
                "Action is unavailable: {}",
                self.describe()
            )));
        }
        Ok(())
    }

    fn verb(&self) -> &'static str {
        match self.verb {
            Verb::CreateNode => "create-node",
            Verb::SetProperty => "set-property",
            Verb::SetContents => NodeAction::SetContents.as_str(),
            Verb::DeleteNode => "delete-node",
        }
    }

    fn describe(&self) -> String {
        let target = match &self.target {
            Target::Node { node_path } => format!("{node_path:?}"),
            Target::Result { step } => format!("the result of step {step}"),
        };
        if matches!(self.verb, Verb::DeleteNode) {
            return format!("delete-node {target} and all its descendants");
        }
        let arguments = self
            .arguments
            .iter()
            .map(|arg| format!("{arg:?}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!("{} {arguments} on {target}", self.verb())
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
        let mut reviewed = Vec::with_capacity(self.steps.len());
        for (index, mut action) in self.steps.into_iter().enumerate() {
            let path = action.target_path(&results, &rewritten)?;
            let file = actions::source_file(&path);
            expected(revisions, &path)?;
            let (mut selected, disk_revision) =
                project.select_preview(&path, active, staged.remove(&file))?;
            super::observe(revisions, &file, &disk_revision)?;
            let available = selected.collect_offers(&path)?;
            action.bind_offer(&available, &path)?;
            let edit = action.prepare(&mut selected, &path, active)?;
            if !active() {
                return Err(io::Error::other("Planning cancelled"));
            }
            rewritten.record(index, action.verb, &path, edit.displaced);
            results.push(edit.path.clone());
            reviewed.push(ReviewedStep {
                action,
                path: edit.path,
                hash: structure::content_hash(&edit.bytes),
            });
            staged.insert(file, edit.bytes);
        }
        Ok(ReviewedPlan(reviewed))
    }
}

impl ReviewedPlan {
    pub(super) fn descriptions(&self) -> Vec<String> {
        self.0.iter().map(|step| step.action.describe()).collect()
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
        for (index, reviewed) in self.0.into_iter().enumerate() {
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
            let result = || {
                let selected = project.select(&target, Some(revision), Some(active))?;
                selected.commit(project, |selected| {
                    let edit = action.prepare(selected, &target, active)?;
                    if edit.path != reviewed.path
                        || structure::content_hash(&edit.bytes) != reviewed.hash
                    {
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
            report(
                format!("Step {number} completed: {}", changed.node_path),
                matches!(action.verb, Verb::DeleteNode).then_some(changed.node_path.as_str()),
            );
            revisions.insert(actions::source_file(&target), new_revision);
            rewritten.record(index, action.verb, &target, displaced);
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
