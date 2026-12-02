use std::collections::BTreeMap;
use std::io;

use ardent_tui::{AgentFeedback, CommittedAgentEdit};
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

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Verb {
    Create,
    Set,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Target {
    Node { node_path: String },
    Result { step: usize, child: CreatedTarget },
}

#[derive(Deserialize)]
enum CreatedTarget {
    #[serde(rename = "")]
    Function,
    #[serde(rename = "return")]
    Return,
}

impl Target {
    fn resolve(self, completed: &[String]) -> io::Result<String> {
        match self {
            Self::Node { node_path } => Ok(node_path),
            Self::Result { step, child } => {
                let function = step
                    .checked_sub(1)
                    .and_then(|index| completed.get(index))
                    .ok_or_else(|| io::Error::other("prior action did not finish"))?;
                Ok(match child {
                    CreatedTarget::Function => function.clone(),
                    CreatedTarget::Return => format!("{function}/return"),
                })
            }
        }
    }
}

impl Step {
    fn validate_result(
        &self,
        previous: &[Step],
        step: usize,
        child: &CreatedTarget,
    ) -> io::Result<()> {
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
        let property = match child {
            CreatedTarget::Function => "visibility",
            CreatedTarget::Return => "declared-type",
        };
        if created_function
            && matches!(self.verb, Verb::Set)
            && matches!(self.arguments.as_slice(), [name, _] if name == property)
        {
            return Ok(());
        }
        Err(io::Error::other(format!(
            "Invalid reference to step {step}: expected set {property} on a previously created Rust function or its return child"
        )))
    }

    fn verb(&self) -> &'static str {
        match self.verb {
            Verb::Create => "create",
            Verb::Set => "set",
        }
    }

    fn describe(&self) -> String {
        let target = match &self.target {
            Target::Node { node_path } => format!("{node_path:?}"),
            Target::Result { step, child } => match child {
                CreatedTarget::Function => format!("the result of step {step}"),
                CreatedTarget::Return => format!("the return child of the result of step {step}"),
            },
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
        revisions: &BTreeMap<String, String>,
    ) -> io::Result<Vec<String>> {
        if self.steps.is_empty() {
            return Err(io::Error::other("The agent proposed no actions"));
        }
        for (index, action) in self.steps.iter().enumerate() {
            if action.arguments.is_empty()
                || matches!(action.verb, Verb::Set) && action.arguments.len() != 2
            {
                return Err(io::Error::other("incomplete action arguments"));
            }
            match &action.target {
                Target::Node { node_path } => {
                    let revision = expected(revisions, node_path)?;
                    let first = &action.arguments[0];
                    let permitted =
                        match action.verb {
                            Verb::Create => project
                                .discover(node_path, Some(revision))?
                                .iter()
                                .any(|s| {
                                    s.child_type == *first
                                        && action.arguments.len() - 1 <= s.arguments.len()
                                        && !s
                                            .arguments
                                            .iter()
                                            .skip(action.arguments.len() - 1)
                                            .any(|a| a.required)
                                }),
                            Verb::Set => project
                                .discover_properties(node_path, Some(revision))?
                                .iter()
                                .any(|p| p.node_path == *node_path && p.property == *first),
                        };
                    if !permitted {
                        return Err(io::Error::other(format!(
                            "Action is unavailable: {}",
                            action.describe()
                        )));
                    }
                }
                Target::Result { step, child } => {
                    action.validate_result(&self.steps[..index], *step, child)?;
                }
            }
        }
        Ok(self.steps.iter().map(Step::describe).collect())
    }

    pub(super) fn execute(
        self,
        project: &Project,
        mut revisions: BTreeMap<String, String>,
        feedback: &AgentFeedback,
    ) -> io::Result<()> {
        let mut results = Vec::<String>::new();
        for (index, action) in self.steps.into_iter().enumerate() {
            if !feedback.active() {
                return Err(io::Error::other("Plan execution cancelled"));
            }
            let target = action.target.resolve(&results)?;
            let revision = expected(&revisions, &target)?;
            let result = match (&action.verb, action.arguments.as_slice()) {
                (Verb::Create, [child_type, args @ ..]) => {
                    project.create_at(&target, Some(revision), child_type, args)
                }
                (Verb::Set, [property, value]) => {
                    project.set_at(&target, Some(revision), property, value)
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
            feedback.status(format!("Step {number} completed: {}", changed.node_path));
            revisions.insert(actions::source_file(&target), new_revision);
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
