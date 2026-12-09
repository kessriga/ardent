use ardent_core::outline;
use ardent_tui::PlanStep;

use super::{ReviewedPlan, Step, Target, Verb};

fn leaf(path: &str) -> &str {
    outline::parent_path(path).map_or(path, |parent| &path[parent.len() + 1..])
}

fn name(path: &str) -> &str {
    let label = leaf(path);
    label.strip_prefix("fn ").unwrap_or(label)
}

impl ReviewedPlan {
    pub(in crate::agent) fn review_steps(&self) -> Vec<PlanStep> {
        self.steps
            .iter()
            .map(|reviewed| {
                let action = &reviewed.action;
                let target = &reviewed.target_path;
                let mut details = vec![
                    format!("target: {target}"),
                    format!("action: {}", action.verb()),
                ];
                let mut using = Vec::new();
                let mut target_ref = &action.target;
                while let Target::Result { step } = target_ref {
                    using.push(format!("step {step}"));
                    target_ref = &self.steps[step - 1].action.target;
                }
                if !using.is_empty() {
                    using.reverse();
                    details.push(format!("using: {}", using.join(", ")));
                }
                let (initialized_type, arguments) = match (action.verb, action.arguments.as_slice())
                {
                    (Verb::CreateNode, [kind]) if !action.initialization.is_empty() => {
                        let fields = action
                            .initialization
                            .iter()
                            .map(|binding| {
                                let label = if binding.owner == "." {
                                    binding.declaration.clone()
                                } else {
                                    format!("{} {}", binding.owner, binding.declaration)
                                };
                                (label, binding.value.clone())
                            })
                            .collect();
                        (Some(kind.clone()), fields)
                    }
                    (Verb::SetProperty, [property, value]) if reviewed.replaces_body => {
                        (None, vec![(property.clone(), value.clone())])
                    }
                    _ => (
                        None,
                        action
                            .arguments
                            .iter()
                            .map(|value| ("argument".into(), value.clone()))
                            .collect(),
                    ),
                };
                PlanStep {
                    reason: action.reason.clone(),
                    summary: action.summary(target, &reviewed.path, reviewed.replaces_body),
                    details,
                    initialized_type,
                    replaces_contents: reviewed.replaces_body,
                    arguments,
                }
            })
            .collect()
    }
}

impl Step {
    fn summary(&self, target: &str, result: &str, replaces_body: bool) -> String {
        let subject = name(target);
        match (self.verb, self.arguments.as_slice()) {
            (Verb::CreateNode, [kind]) if kind == "rust.fn" => {
                format!("Create function {}", name(result))
            }
            (Verb::CreateNode, [kind]) if kind == "rust.parameter" => {
                let declared = self
                    .initialization
                    .iter()
                    .find(|b| b.declaration == "rust.parameter.declared-type" && b.owner == ".")
                    .map(|b| format!(": {}", b.value))
                    .unwrap_or_default();
                let owner = outline::parent_path(target).map(name).unwrap_or(subject);
                format!("Add parameter {}{declared} to {owner}", name(result))
            }
            (Verb::CreateNode, [kind]) => format!("Create {kind} {}", leaf(result)),
            (Verb::SetProperty, _) if replaces_body => {
                format!(
                    "Set body of {}",
                    outline::parent_path(target).map(name).unwrap_or(subject)
                )
            }
            (Verb::SetProperty, [property, value]) => {
                let label = property
                    .rsplit('.')
                    .next()
                    .unwrap_or(property)
                    .replace('-', " ");
                if value.contains('\n') {
                    format!("Set {label} on {subject}")
                } else {
                    format!("Set {label} to {value} on {subject}")
                }
            }
            (Verb::DeleteNode, _) => format!("Delete subtree {target} and all its descendants"),
            (Verb::MoveNode, [direction, sibling]) => {
                format!("Move subtree {subject} {direction} {}", leaf(sibling))
            }
            _ => self.verb().into(),
        }
    }
}
