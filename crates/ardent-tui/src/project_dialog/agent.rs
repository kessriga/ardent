use super::review::{PlanOutline, PlanStep};
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::sync::{Weak, mpsc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Speaker {
    Reader,
    Agent,
}

#[derive(Clone)]
pub struct ConversationTurn {
    pub speaker: Speaker,
    pub target: String,
    pub property: Option<String>,
    pub text: String,
}

impl ConversationTurn {
    pub(super) fn selection(&self) -> (&str, Option<&str>) {
        (&self.target, self.property.as_deref())
    }
}

/// A prompt and the outline selection the reader was looking at when composing it.
#[derive(Clone)]
pub struct AgentRequest {
    pub file: String,
    pub node_path: String,
    pub property: Option<String>,
    pub revision: String,
    pub prompt: String,
    pub observed_revisions: BTreeMap<String, String>,
    pub history: Vec<ConversationTurn>,
    pub clarifications: Vec<(String, String)>,
}

pub(super) fn target_label(node: &str, property: Option<&str>) -> String {
    match property {
        Some(name) => format!("{node} ⁘{name}"),
        None => node.to_owned(),
    }
}

impl AgentRequest {
    pub(super) fn label(&self) -> String {
        target_label(&self.node_path, self.property.as_deref())
    }
}

/// A worker can report progress and check whether the reader still wants this operation.
pub struct AgentFeedback {
    pub(super) messages: mpsc::Sender<Progress>,
    pub(super) lifetime: Weak<()>,
}

pub(super) struct Progress {
    pub message: String,
    pub selection: Option<String>,
}

impl AgentFeedback {
    pub fn status(&self, message: impl Into<String>) {
        self.report(message.into(), None);
    }

    /// Select the surviving parent after deletion or the moved node after a reorder.
    pub fn report(&self, message: String, selection: Option<&str>) {
        let _ = self.messages.send(Progress {
            message,
            selection: selection.map(str::to_owned),
        });
        ardent_execution::wake();
    }

    pub fn active(&self) -> bool {
        self.lifetime.strong_count() > 0
    }
}

type Execute = Box<dyn FnOnce(&AgentFeedback) -> io::Result<()> + Send>;

/// Return this error when an approved step reached disk and only its sync needs retrying.
#[derive(Debug)]
pub struct CommittedAgentEdit {
    pub step: usize,
    pub node_path: String,
    pub error: String,
}

impl fmt::Display for CommittedAgentEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Step {} wrote {}. Sync failed: {}",
            self.step, self.node_path, self.error
        )
    }
}

impl std::error::Error for CommittedAgentEdit {}

/// Render the steps from the validated plan captured by the one-use execution callback.
pub struct AgentPlan {
    pub(super) outline: PlanOutline,
    pub(super) execute: Execute,
}

impl AgentPlan {
    pub fn new(
        steps: Vec<(String, String)>,
        execute: impl FnOnce(&AgentFeedback) -> io::Result<()> + Send + 'static,
    ) -> io::Result<Self> {
        Self::reviewed(
            steps
                .into_iter()
                .map(|(summary, reason)| PlanStep {
                    summary,
                    reason,
                    details: Vec::new(),
                    initialized_type: None,
                    moves: Vec::new(),
                    replacements: Vec::new(),
                    replaces_contents: false,
                    arguments: Vec::new(),
                })
                .collect(),
            execute,
        )
    }

    pub fn reviewed(
        steps: Vec<PlanStep>,
        execute: impl FnOnce(&AgentFeedback) -> io::Result<()> + Send + 'static,
    ) -> io::Result<Self> {
        if steps.is_empty() || steps.iter().any(|step| step.summary.trim().is_empty()) {
            return Err(io::Error::other("The agent supplied an empty plan."));
        }
        if steps.iter().any(|step| step.reason.trim().is_empty()) {
            return Err(io::Error::other("Each plan step requires a reason."));
        }
        Ok(Self {
            outline: PlanOutline::new(steps),
            execute: Box::new(execute),
        })
    }
}

pub enum AgentReply {
    Answer(String),
    Plan(AgentPlan),
    Clarify {
        question: String,
        observed_revisions: BTreeMap<String, String>,
    },
}

/// The project host supplies read-only discovery while a plan is being prepared.
pub trait HostedAgent: Send + Sync {
    fn plan(&self, request: AgentRequest, feedback: &AgentFeedback) -> io::Result<AgentReply>;
}
