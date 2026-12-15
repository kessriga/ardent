use std::sync::Arc;
use std::{io, mem};

use ratatui::text::Line;

use super::{
    AgentReply, AgentRequest, ConversationTurn, Dialog, DialogKind, HostedAgent, Speaker, Stage,
    agent, review_text,
};
use crate::create::arguments::Arguments;
use crate::keymap::{Action, Context};
use crate::{Browser, Document, OpenFile, render};

fn missing_target() -> io::Error {
    io::Error::other("The target is no longer available. Select a node and submit a new request.")
}

fn loaded_revision(doc: Document, request: &AgentRequest) -> io::Result<String> {
    super::document_revision(&doc, request).ok_or_else(missing_target)?;
    Ok(doc.action_revision)
}

impl Dialog {
    fn submission_revision(
        &self,
        opened: Option<&OpenFile>,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> io::Result<String> {
        if opened.is_some_and(|file| file.path == self.request.file) {
            return self
                .target_revision(opened)
                .map(str::to_owned)
                .ok_or_else(missing_target);
        }
        loaded_revision(load(&self.request.file)?, &self.request)
    }

    pub(super) fn plan(
        &mut self,
        agent: Arc<dyn HostedAgent>,
        opened: Option<&OpenFile>,
        history: &mut Vec<ConversationTurn>,
        loader: Option<Arc<crate::terminal::Loader>>,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) {
        let answer = &self.input.values[0];
        let parked = matches!(self.stage, Stage::Prompt)
            && opened.is_none_or(|file| file.path != self.request.file);
        let background = loader.filter(|_| parked || self.request.property.is_some());
        if matches!(self.stage, Stage::Clarify { .. })
            && self.request.property.is_some()
            && background.is_none()
            && let Err(error) = self.submission_revision(opened, load)
        {
            self.stage = Stage::Failed(error.to_string());
            return;
        }
        match &mut self.stage {
            Stage::Prompt => {
                let revision = if parked && background.is_some() {
                    self.request.revision.clone()
                } else {
                    match self.submission_revision(opened, load) {
                        Ok(revision) => revision,
                        Err(error) => {
                            self.stage = Stage::Failed(error.to_string());
                            return;
                        }
                    }
                };
                self.request.clarifications.clear();
                self.request.observed_revisions.clear();
                self.request.revision = revision;
                self.request.prompt.clone_from(answer);
            }
            Stage::Clarify {
                revision,
                question,
                observed_revisions,
            } => {
                self.request.revision = mem::take(revision);
                self.request.observed_revisions = mem::take(observed_revisions);
                self.request
                    .clarifications
                    .push((question.clone(), answer.clone()))
            }
            _ => return,
        }
        let mut request = self.request.clone();
        request.history.clone_from(history);
        history.push(ConversationTurn {
            speaker: Speaker::Reader,
            target: self.request.node_path.clone(),
            property: self.request.property.clone(),
            text: mem::take(&mut self.input.values[0]),
        });
        self.input.caret = 0;
        self.work(false, "Asking agent…", move |feedback| {
            if let Some(load) = background {
                let current = loaded_revision(load(&request.file)?, &request)?;
                if parked {
                    request.revision = current;
                }
            }
            let revision = request.revision.clone();
            match agent.plan(request, feedback)? {
                AgentReply::Answer(answer) => Ok(Stage::Answer(answer)),
                AgentReply::Plan(plan) => Ok(Stage::Review(plan)),
                AgentReply::Clarify {
                    question,
                    observed_revisions,
                } => Ok(Stage::Clarify {
                    revision,
                    question,
                    observed_revisions,
                }),
            }
        });
        self.scroll = usize::MAX;
    }
}

impl Browser {
    pub(crate) fn bar_input(&self) -> Option<&Arguments> {
        if self.dialog.as_ref().is_some_and(|dialog| !dialog.minimized) {
            return None;
        }
        self.bar.as_ref().map(|bar| &bar.input)
    }

    pub(crate) fn resume_from_bar(&mut self) {
        if self
            .dialog
            .iter()
            .chain(&self.background_dialog)
            .any(|dialog| dialog.kind == DialogKind::Agent)
        {
            self.open_dialog(Action::AskAgent);
        }
    }

    fn pending_agent(&self) -> Option<&Dialog> {
        self.dialog
            .iter()
            .chain(&self.background_dialog)
            .find(|dialog| {
                dialog.kind == DialogKind::Agent
                    && matches!(
                        dialog.stage,
                        Stage::Waiting
                            | Stage::Clarify { .. }
                            | Stage::Review(_)
                            | Stage::Refresh(..)
                    )
            })
    }

    pub(crate) fn submit_bar_question(&mut self, load: &impl Fn(&str) -> io::Result<Document>) {
        if self.agent.is_none() {
            self.closed_draft_message =
                Some("Hosted agent unavailable. Start a command with >.".into());
            return;
        }
        if self.pending_agent().is_some() {
            return;
        }
        let Some(selection) = self.bar_selection() else {
            self.closed_draft_message = Some("Select a node or property to ask the agent.".into());
            return;
        };
        let Some(mut next) = self.new_dialog(Action::AskAgent) else {
            self.closed_draft_message = Some("Select an outline node to ask the agent.".into());
            return;
        };
        let (Some(bar), Some(agent)) = (self.bar.take(), &self.agent) else {
            return;
        };
        next.input = bar.input;
        next.request.node_path = selection.node;
        next.request.property = selection.property;
        next.plan(
            agent.clone(),
            self.opened.as_ref(),
            &mut self.conversation,
            self.loader.clone(),
            load,
        );
        if let Some(previous) = self.dialog.replace(next)
            && previous.kind == DialogKind::Actions
        {
            self.background_dialog = Some(previous);
        }
    }

    pub(crate) fn agent_notice(&self) -> Option<String> {
        if self.in_command_line() {
            return None;
        }
        if self.bar_input().is_some()
            && let Some(dialog) = self.pending_agent()
        {
            let status = if dialog.unread.is_some() {
                "Agent request ready"
            } else {
                "Pending request"
            };
            return Some(format!(
                "{status} for {}. {}",
                review_text(&dialog.request.label()),
                self.reopen_hint(Action::AskAgent)
            ));
        }
        let command = self
            .dialog
            .iter()
            .chain(&self.background_dialog)
            .find_map(|dialog| dialog.ready_command())?;
        Some(format!(
            "Agent request ready. {}",
            self.reopen_hint(command)
        ))
    }

    fn reopen_hint(&self, command: Action) -> String {
        if command == Action::AskAgent && self.bar_input().is_some() {
            return "Press Tab in the message bar to reopen.".into();
        }
        let keys = self.keymap.keys(Context::Outline, command);
        if !keys.is_empty() {
            return format!("Press {keys} in the outline to review.");
        }
        let compose = self.keymap.keys(Context::Outline, Action::ComposeAgent);
        if command == Action::AskAgent && !compose.is_empty() {
            return format!("Press {compose} in the outline, then Tab to reopen.");
        }
        "No outline shortcut is bound for this dialog.".into()
    }
}

pub(super) fn transcript_lines(turns: &[ConversationTurn]) -> Vec<String> {
    let mut lines = Vec::new();
    let multiple_targets = turns
        .windows(2)
        .any(|pair| pair[0].selection() != pair[1].selection());
    let mut previous = None;
    for turn in turns {
        let target = turn.selection();
        if multiple_targets && previous != Some(target) {
            let label = agent::target_label(target.0, target.1);
            lines.push(format!("Ask agent: {}", review_text(&label)));
        }
        previous = Some(target);
        let speaker = match turn.speaker {
            Speaker::Reader => "You",
            Speaker::Agent => "Agent",
        };
        let mut body = turn.text.split('\n').map(review_text);
        lines.push(format!("{speaker}: {}", body.next().unwrap_or_default()));
        lines.extend(body.map(|line| format!("    {line}")));
    }
    lines
}

pub(crate) fn input_line(input: &Arguments, prefix: &str, width: u16) -> Line<'static> {
    let value = &input.values[input.focus];
    let caret = review_text(&value[..input.caret]).len();
    render::editable_line(
        prefix.to_owned(),
        &review_text(value),
        caret,
        usize::from(width),
        |s, _| Line::from(s),
    )
}
