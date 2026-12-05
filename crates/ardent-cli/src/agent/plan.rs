use std::collections::{BTreeMap, BTreeSet};
use std::io;

use ardent_core::actions::{ArgumentEditor, AvailableActions, NodeAction};
use ardent_core::outline;
use ardent_core::tags::{ActionVerb, TagDefinitions};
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
pub(super) struct ReviewedPlan(Vec<Step>);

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

#[derive(Clone)]
enum ReviewedNode {
    Existing(String),
    Created { properties: Vec<String> },
}

impl ReviewedNode {
    fn created(child_type: &str, definitions: &TagDefinitions) -> io::Result<Self> {
        // The hosted contract supports these follow-up edits on a newly created Rust function.
        let mut properties = Vec::new();
        if child_type == "rust.fn" && definitions.contains_tag(child_type) {
            for choice in definitions
                .action_declarations(child_type, &[])
                .map_err(io::Error::other)?
            {
                let Some((_, local)) = choice.target.rsplit_once('.') else {
                    continue;
                };
                if choice.verb == ActionVerb::SetProperty
                    && matches!(local, "name" | "visibility" | "return-type")
                    && definitions.is_format_member(child_type, &choice.target)
                {
                    properties.push(choice.target);
                }
            }
        }
        Ok(Self::Created { properties })
    }
}

impl Step {
    fn review_target(&mut self, results: &[ReviewedNode]) -> io::Result<(ReviewedNode, usize)> {
        let step = match &self.target {
            Target::Node { node_path } => {
                return Ok((ReviewedNode::Existing(node_path.clone()), 0));
            }
            Target::Result { step } => *step,
        };
        let target = step
            .checked_sub(1)
            .and_then(|index| results.get(index))
            .ok_or_else(|| io::Error::other(format!("Invalid reference to step {step}")))?;
        if let ReviewedNode::Created { properties } = target {
            let unavailable = || {
                io::Error::other(format!(
                    "Invalid reference to step {step}: unavailable action for this step result"
                ))
            };
            let (Verb::SetProperty, [name, _]) = (self.verb, self.arguments.as_mut_slice()) else {
                return Err(unavailable());
            };
            let mut matches = properties
                .iter()
                .filter(|key| key.rsplit_once('.').is_some_and(|(_, local)| local == name));
            let (Some(key), None) = (matches.next(), matches.next()) else {
                return Err(unavailable());
            };
            name.clone_from(key);
        }
        Ok((target.clone(), step))
    }

    fn bind_offer(&mut self, available: &AvailableActions, path: &str) -> io::Result<()> {
        let permitted = match (self.verb, self.arguments.as_mut_slice()) {
            (Verb::CreateNode, [child, args @ ..]) => available.create.iter().any(|s| {
                s.child_type == *child
                    && args.len() <= s.arguments.len()
                    && !s.arguments.iter().skip(args.len()).any(|a| a.required)
            }),
            (Verb::SetProperty, [property, _]) => {
                if let Some(offer) = available
                    .set_property
                    .iter()
                    .find(|offer| offer.node_path == path && offer.property == *property)
                {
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
        mut self,
        project: &Project,
        revisions: &mut BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<ReviewedPlan> {
        if self.steps.is_empty() {
            return Err(io::Error::other("The agent proposed no actions"));
        }
        let mut rewritten = ChangedTargets::default();
        let mut results = Vec::new();
        for (index, action) in self.steps.iter_mut().enumerate() {
            if !matches!(
                (action.verb, action.arguments.as_slice()),
                (Verb::DeleteNode, [])
                    | (Verb::CreateNode, [_, ..])
                    | (Verb::SetProperty, [_, _])
                    | (Verb::SetContents, [_])
            ) {
                return Err(io::Error::other("invalid action arguments"));
            }
            let (target, since) = action.review_target(&results)?;
            if let ReviewedNode::Existing(path) = &target {
                if rewritten.includes(since, path) {
                    return Err(io::Error::other(
                        "A prior action changes this target. Review the new outline first.",
                    ));
                }
                expected(revisions, path)?;
                if matches!(action.verb, Verb::DeleteNode) {
                    let (parent, revision, displaced) =
                        project.review_delete(path, None, Some(active))?;
                    super::observe(revisions, &actions::source_file(path), &revision)?;
                    rewritten.record(index, action.verb, path, displaced);
                    results.push(ReviewedNode::Existing(parent));
                    continue;
                }
                let property =
                    matches!(action.verb, Verb::SetProperty).then(|| action.arguments[0].as_str());
                let (available, displaced, definitions) =
                    project.review_actions(path, None, Some(active), property)?;
                super::observe(revisions, &actions::source_file(path), &available.revision)?;
                action.bind_offer(&available, path)?;
                rewritten.record(index, action.verb, path, displaced);
                if matches!(action.verb, Verb::CreateNode) {
                    results.push(ReviewedNode::created(&action.arguments[0], &definitions)?);
                    continue;
                }
            }
            results.push(target);
        }
        Ok(ReviewedPlan(self.steps))
    }
}

impl ReviewedPlan {
    pub(super) fn descriptions(&self) -> Vec<String> {
        self.0.iter().map(Step::describe).collect()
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
        for (index, action) in self.0.into_iter().enumerate() {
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
                (Verb::CreateNode, [child_type, args @ ..]) => {
                    project.create_at(&target, Some(revision), child_type, args, Some(active))
                }
                (Verb::SetProperty, [declaration, value]) => project
                    .set_reviewed_property(&target, revision, declaration, value, active)
                    .map(|(changed, revision, paths)| {
                        displaced = paths;
                        (changed, revision)
                    }),
                (Verb::SetContents, [value]) => project.edit_node_at(
                    &target,
                    Some(revision),
                    NodeAction::SetContents,
                    value,
                    Some(active),
                ),
                (Verb::DeleteNode, []) => project
                    .delete_at(&target, Some(revision), Some(active))
                    .map(|(changed, revision, paths)| {
                        displaced = paths;
                        (changed, revision)
                    }),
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
