use std::collections::{BTreeMap, BTreeSet};
use std::io;

use ardent_core::actions::{ArgumentEditor, AvailableActions, NodeAction};
use ardent_core::outline;
use ardent_tui::CommittedAgentEdit;
use serde::Deserialize;

use crate::sync::{Project, actions};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    verb: Verb,
    target: Target,
    arguments: Vec<String>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Verb {
    Create,
    Set,
    SetName,
    EditContents,
}

impl Verb {
    fn node_edit(self) -> Option<NodeAction> {
        match self {
            Self::SetName => Some(NodeAction::SetName),
            Self::EditContents => Some(NodeAction::EditContents),
            _ => None,
        }
    }
}

enum Displaced {
    Property(BTreeSet<String>),
    Node(NodeAction, String),
}

#[derive(Default)]
struct ChangedTargets(Vec<(usize, Displaced)>);

impl ChangedTargets {
    fn record(&mut self, index: usize, verb: Verb, path: &str, properties: BTreeSet<String>) {
        if let Some(action) = verb.node_edit() {
            self.0
                .push((index, Displaced::Node(action, path.to_owned())));
        } else if !properties.is_empty() {
            self.0.push((index, Displaced::Property(properties)));
        }
    }

    fn includes(&self, since: usize, path: &str) -> bool {
        self.0
            .iter()
            .rev()
            .take_while(|(step, _)| *step >= since)
            .any(|(_, changed)| match changed {
                Displaced::Property(paths) => paths.contains(path),
                Displaced::Node(action, target) => {
                    (*action == NodeAction::SetName && path == target)
                        || std::iter::successors(outline::parent_path(path), |p| {
                            outline::parent_path(p)
                        })
                        .any(|p| p == target)
                }
            })
    }
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Target {
    Node { node_path: String },
    Result { step: usize },
}

impl Target {
    fn resolve(self, completed: &[String]) -> io::Result<String> {
        match self {
            Self::Node { node_path } => Ok(node_path),
            Self::Result { step } => step
                .checked_sub(1)
                .and_then(|index| completed.get(index))
                .cloned()
                .ok_or_else(|| io::Error::other("prior action did not finish")),
        }
    }
}

impl Step {
    fn validate_result(&self, previous: &[Step], step: usize) -> io::Result<()> {
        let created_function = step
            .checked_sub(1)
            .and_then(|index| previous.get(index))
            .is_some_and(|source| {
                matches!(source.verb, Verb::Create)
                    && source
                        .arguments
                        .first()
                        .is_some_and(|kind| kind == "rust.fn")
            });
        if created_function
            && matches!(self.verb, Verb::Set)
            && matches!(self.arguments.as_slice(), [name, _] if matches!(name.as_str(), "visibility" | "return-type"))
        {
            return Ok(());
        }
        Err(io::Error::other(format!(
            "Invalid reference to step {step}: unavailable action for this step result"
        )))
    }

    fn check_offer(&self, available: &AvailableActions, path: &str) -> io::Result<()> {
        let first = &self.arguments[0];
        let permitted = match self.verb {
            Verb::Create => available.create.iter().any(|s| {
                s.child_type == *first
                    && self.arguments.len() - 1 <= s.arguments.len()
                    && !s
                        .arguments
                        .iter()
                        .skip(self.arguments.len() - 1)
                        .any(|a| a.required)
            }),
            Verb::Set => available
                .set
                .iter()
                .any(|p| p.node_path == path && p.property == *first),
            Verb::SetName | Verb::EditContents => {
                let offer = available
                    .node_edits
                    .iter()
                    .find(|p| p.node_path == path && Some(p.action) == self.verb.node_edit());
                if offer.is_some_and(|p| p.editor == ArgumentEditor::SingleLine)
                    && first.contains(['\r', '\n'])
                {
                    return Err(io::Error::other("this action requires one line of text"));
                }
                offer.is_some()
            }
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
            Verb::Create => "create",
            Verb::Set => "set",
            Verb::SetName => NodeAction::SetName.as_str(),
            Verb::EditContents => NodeAction::EditContents.as_str(),
        }
    }

    fn describe(&self) -> String {
        let target = match &self.target {
            Target::Node { node_path } => format!("{node_path:?}"),
            Target::Result { step } => format!("the result of step {step}"),
        };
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
        &self,
        project: &Project,
        revisions: &mut BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<String>> {
        if self.steps.is_empty() {
            return Err(io::Error::other("The agent proposed no actions"));
        }
        let mut rewritten = ChangedTargets::default();
        let mut origins = Vec::<Option<&str>>::new();
        for (index, action) in self.steps.iter().enumerate() {
            if action.arguments.is_empty()
                || matches!(action.verb, Verb::Set) && action.arguments.len() != 2
                || action.verb.node_edit().is_some() && action.arguments.len() != 1
            {
                return Err(io::Error::other("incomplete action arguments"));
            }
            // Existing nodes retain their first observed path for checking later step references
            // before approval. A created function has no concrete path until its create commits.
            let (origin, since) = match &action.target {
                Target::Node { node_path } => (Some(node_path.as_str()), 0),
                Target::Result { step } => {
                    let origin = step
                        .checked_sub(1)
                        .and_then(|i| origins.get(i))
                        .copied()
                        .flatten();
                    if origin.is_none() {
                        action.validate_result(&self.steps[..index], *step)?;
                    }
                    (origin, *step)
                }
            };
            if let Some(path) = origin {
                if rewritten.includes(since, path) {
                    return Err(io::Error::other(
                        "A prior action changes this target. Review the new outline first.",
                    ));
                }
                expected(revisions, path)?;
                let property =
                    matches!(action.verb, Verb::Set).then(|| action.arguments[0].as_str());
                let (available, displaced) =
                    project.review_actions(path, None, Some(active), property)?;
                super::observe(revisions, &actions::source_file(path), &available.revision)?;
                action.check_offer(&available, path)?;
                rewritten.record(index, action.verb, path, displaced);
            }
            origins.push(origin.filter(|_| !matches!(action.verb, Verb::Create)));
        }
        Ok(self.steps.iter().map(Step::describe).collect())
    }

    pub(super) fn execute(
        self,
        project: &Project,
        mut revisions: BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
        status: &dyn Fn(String),
    ) -> io::Result<()> {
        let mut results = Vec::<String>::new();
        let mut rewritten = ChangedTargets::default();
        for (index, action) in self.steps.into_iter().enumerate() {
            if !active() {
                return Err(io::Error::other("Plan execution cancelled"));
            }
            let since = match &action.target {
                Target::Node { .. } => 0,
                Target::Result { step } => *step,
            };
            let target = action.target.resolve(&results)?;
            if rewritten.includes(since, &target) {
                return Err(io::Error::other(
                    "a prior action replaced the target of this step",
                ));
            }
            let revision = expected(&revisions, &target)?;
            let mut displaced = BTreeSet::new();
            let result = match (&action.verb, action.arguments.as_slice()) {
                (Verb::Create, [child_type, args @ ..]) => {
                    project.create_at(&target, Some(revision), child_type, args)
                }
                (Verb::Set, [property, value]) => project
                    .set_with_displaced(&target, Some(revision), property, value)
                    .map(|(changed, revision, paths)| {
                        displaced = paths;
                        (changed, revision)
                    }),
                (Verb::SetName, [value]) => {
                    project.edit_node_at(&target, Some(revision), NodeAction::SetName, value)
                }
                (Verb::EditContents, [value]) => {
                    project.edit_node_at(&target, Some(revision), NodeAction::EditContents, value)
                }
                _ => Err(io::Error::other("invalid arguments")),
            };
            let number = index + 1;
            let (changed, new_revision) = result.map_err(|e| {
                io::Error::other(format!(
                    "Step {number} rejected after {index} completed: {e}"
                ))
            })?;
            if let Some(error) = changed.refresh_error {
                return Err(io::Error::other(CommittedAgentEdit {
                    step: number,
                    node_path: changed.node_path,
                    error,
                }));
            }
            status(format!("Step {number} completed: {}", changed.node_path));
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
