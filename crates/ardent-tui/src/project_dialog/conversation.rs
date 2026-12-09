use std::io;
use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::Line;

use super::{
    AgentReply, ConversationTurn, Dialog, DialogKind, HostedAgent, Speaker, Stage, review_text,
};
use crate::create::arguments::Arguments;
use crate::keymap::{Action, Context};
use crate::{Browser, Document, OpenFile, render};

impl Dialog {
    fn submission_revision(
        &self,
        opened: Option<&OpenFile>,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> io::Result<String> {
        let missing = || {
            io::Error::other(
                "The target is no longer available. Select a node and submit a new request.",
            )
        };
        if opened.is_some_and(|file| file.path == self.request.file) {
            return self
                .target_revision(opened)
                .map(str::to_owned)
                .ok_or_else(missing);
        }
        let doc = load(&self.request.file)?;
        if doc
            .outline
            .nodes
            .iter()
            .any(|node| node.path == self.request.node_path)
        {
            Ok(doc.action_revision)
        } else {
            Err(missing())
        }
    }

    pub(super) fn plan(
        &mut self,
        agent: Arc<dyn HostedAgent>,
        opened: Option<&OpenFile>,
        history: &mut Vec<ConversationTurn>,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) {
        let answer = &self.input.values[0];
        match &mut self.stage {
            Stage::Prompt => {
                let revision = match self.submission_revision(opened, load) {
                    Ok(revision) => revision,
                    Err(error) => {
                        self.stage = Stage::Failed(error.to_string());
                        return;
                    }
                };
                self.request.clarifications.clear();
                self.request.observed_revisions.clear();
                self.request.revision = revision;
                self.request.prompt.clone_from(answer);
            }
            Stage::Clarify {
                question,
                observed_revisions,
            } => {
                self.request.observed_revisions = std::mem::take(observed_revisions);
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
            text: std::mem::take(&mut self.input.values[0]),
        });
        self.input.caret = 0;
        self.work(false, "Asking agent…", move |feedback| {
            match agent.plan(request, feedback)? {
                AgentReply::Answer(answer) => Ok(Stage::Answer(answer)),
                AgentReply::Plan(plan) => Ok(Stage::Review(plan)),
                AgentReply::Clarify {
                    question,
                    observed_revisions,
                } => Ok(Stage::Clarify {
                    question,
                    observed_revisions,
                }),
            }
        });
        self.scroll = usize::MAX;
    }
}

impl Browser {
    pub(crate) fn agent_draft_input(&self) -> Option<&Arguments> {
        if self.dialog.as_ref().is_some_and(|dialog| !dialog.minimized) {
            return None;
        }
        self.agent_draft.as_ref()
    }

    pub(crate) fn agent_draft_key(
        &mut self,
        key: KeyEvent,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> bool {
        let Some(input) = &mut self.agent_draft else {
            return false;
        };
        let modifiers = key.modifiers - KeyModifiers::SHIFT;
        if !modifiers.is_empty() {
            if modifiers == (KeyModifiers::CONTROL | KeyModifiers::ALT)
                && matches!(key.code, KeyCode::Char(_))
            {
                input.edit(key.code);
            }
            return true;
        }
        match key.code {
            KeyCode::Esc => self.agent_draft = None,
            KeyCode::Enter if !input.values[0].trim().is_empty() => self.submit_bar_question(load),
            KeyCode::Enter => {}
            key => {
                input.edit(key);
            }
        }
        true
    }

    fn submit_bar_question(&mut self, load: &impl Fn(&str) -> io::Result<Document>) {
        let pending = self
            .dialog
            .iter()
            .chain(&self.background_dialog)
            .any(|dialog| {
                dialog.kind == DialogKind::Agent
                    && matches!(
                        dialog.stage,
                        Stage::Waiting
                            | Stage::Clarify { .. }
                            | Stage::Review(_)
                            | Stage::Refresh(..)
                    )
            });
        if pending {
            self.open_dialog(Action::AskAgent);
            self.confirmation = Some((
                "Finish the pending agent request. Your question is still in the message bar."
                    .into(),
                std::time::Instant::now(),
            ));
            return;
        }
        let Some(mut next) = self.new_dialog(Action::AskAgent) else {
            self.closed_draft_message = Some("Select an outline node to ask the agent.".into());
            return;
        };
        let (Some(input), Some(agent)) = (self.agent_draft.take(), &self.agent) else {
            return;
        };
        next.input = input;
        next.plan(
            agent.clone(),
            self.opened.as_ref(),
            &mut self.conversation,
            load,
        );
        if let Some(previous) = self.dialog.replace(next)
            && previous.kind == DialogKind::Actions
        {
            self.background_dialog = Some(previous);
        }
    }

    pub(crate) fn agent_ready_notice(&self) -> Option<String> {
        let command = self
            .dialog
            .iter()
            .chain(&self.background_dialog)
            .find_map(|dialog| dialog.ready_command())?;
        let keys = self.keymap.keys(Context::Outline, command);
        Some(format!(
            "Agent request ready. Press {keys} in the outline to review."
        ))
    }
}

pub(super) fn transcript_lines(turns: &[ConversationTurn]) -> Vec<String> {
    let mut lines = Vec::new();
    let multiple_targets = turns
        .windows(2)
        .any(|pair| pair[0].target != pair[1].target);
    let mut previous = None;
    for turn in turns {
        if multiple_targets && previous != Some(&turn.target) {
            lines.push(format!("Ask agent: {}", review_text(&turn.target)));
        }
        previous = Some(&turn.target);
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
    let value = &input.values[0];
    let caret = review_text(&value[..input.caret]).len();
    render::editable_line(
        prefix.to_owned(),
        &review_text(value),
        caret,
        usize::from(width),
        |s, _| Line::from(s),
    )
}
