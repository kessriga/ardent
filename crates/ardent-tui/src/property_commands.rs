//! Resolve commands on concrete property rows. The editor owns publication and refresh.
use std::io;
use std::pin::Pin;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::sync::{Weak, mpsc::Receiver};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Instant;

use ardent_core::commands::{
    Command, CommandError, Interaction, NodeCommands, Question, Response, Target,
};
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::ValueType;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::render::Paging;
use crate::{Browser, Document, Screen};

pub type CommandFuture = Pin<Box<dyn Future<Output = Result<String, CommandError>> + Send>>;
pub type RunCommand =
    dyn Fn(String, String, Vec<String>, Interaction) -> CommandFuture + Send + Sync;

impl Document {
    pub fn node_commands(&self, node: usize) -> Option<NodeCommands> {
        let selected = self.outline.nodes.get(node)?;
        let tags = self.tags.get(&node).map_or(&[][..], Vec::as_slice);
        Some(NodeCommands::for_node(
            selected,
            &self.action_revision,
            &self.tag_definitions,
            tags,
        ))
    }

    pub fn property_commands(&self, node: usize, row: usize) -> Vec<Command> {
        let position = (node, row);
        let Some(edit) = self.edits.get(&position) else {
            return vec![];
        };
        if !matches!(
            edit.kind,
            EditKind::Tag { .. } | EditKind::UnsetTag { .. } | EditKind::Stored
        ) || edit.original.is_empty()
            || self.expressions.contains_key(&position)
        {
            return vec![];
        }
        let Some((declaration, definition)) = self.property_definition(node, row) else {
            return vec![];
        };
        let Some(kind @ ValueType::Plugin(name)) = definition.kind() else {
            return vec![];
        };
        let Some(provider) = self.value_types.get(name.as_str()) else {
            return vec![];
        };
        if provider.run_command.is_none() || !provider.values.contains_key(&edit.original) {
            return vec![];
        }
        let base = self.tag_definitions.property_base(Some(kind));
        self.tag_definitions
            .commands(base, &[])
            .into_iter()
            .filter_map(|(id, title)| {
                let signature = provider.commands.get(id.as_str())?;
                Some(Command::property(
                    id,
                    title,
                    &self.action_revision,
                    signature,
                    declaration,
                    kind,
                    edit.clone(),
                ))
            })
            .collect()
    }

    /// Recheck the original selection even when invoked without the picker.
    pub fn prepare_property_command(
        &self,
        position: (usize, usize),
        command: &Command,
        arguments: &[String],
        ui: Interaction,
    ) -> Result<CommandFuture, CommandError> {
        self.start_property_command(position, command, Some(arguments), ui)
    }

    fn start_property_command(
        &self,
        position: (usize, usize),
        command: &Command,
        supplied: Option<&[String]>,
        ui: Interaction,
    ) -> Result<CommandFuture, CommandError> {
        let Target::Property {
            kind: ValueType::Plugin(name),
            edit,
            arguments,
            ..
        } = command.target()
        else {
            return Err(CommandError::Unavailable("Select a property"));
        };
        if !self
            .property_commands(position.0, position.1)
            .contains(command)
        {
            return Err(CommandError::Unavailable(
                "Command unavailable or property changed",
            ));
        }
        let run = self
            .value_types
            .get(name.as_str())
            .and_then(|p| p.run_command.clone())
            .ok_or(CommandError::Unavailable("Command provider unavailable"))?;
        let id = command.id().as_str().to_owned();
        let text = edit.original.clone();
        if let Some(values) = supplied {
            if values.len() != arguments.len()
                || arguments
                    .iter()
                    .zip(values)
                    .any(|(arg, value)| arg.value_type.parse(value).is_none())
            {
                return Err(CommandError::Arguments(format!(
                    "Invalid arguments for {}",
                    command.id()
                )));
            }
            return Ok(run(id, text, values.to_vec(), ui));
        }
        let arguments = arguments.clone();
        Ok(Box::pin(async move {
            let mut values = Vec::new();
            for arg in arguments {
                values.push(
                    ui.prompt(format!("{} ({})", arg.name, arg.value_type.type_name()))
                        .await?,
                );
            }
            run(id, text, values, ui).await
        }))
    }
}

struct CommandWake(AtomicBool);
impl Wake for CommandWake {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Release);
        ardent_execution::wake();
    }
}

pub(super) struct Running {
    ready: Arc<CommandWake>,
    choices: Vec<Command>,
    selected: usize,
    ui: Interaction,
    future: Option<CommandFuture>,
    input: String,
    pub scroll: usize,
}

impl Running {
    pub fn status(&self) -> String {
        let command = &self.choices[self.selected];
        let label = format!("{} {}", command.id(), command.title());
        let text = match self.ui.pending() {
            Some(Question::Prompt(prompt)) => format!("{prompt:?}  {}▏ · Enter submit", self.input),
            Some(Question::Result(result)) => format!("{result:?} · Enter continue"),
            Some(Question::Confirm(message)) => format!("{message:?} · y/n"),
            Some(Question::Review(candidate)) => {
                let Target::Property {
                    edit, declaration, ..
                } = command.target()
                else {
                    return String::new();
                };
                format!(
                    "Review {:?} ⁘{declaration}  {:?} → {candidate:?} · y apply · n cancel",
                    edit.node, edit.original
                )
            }
            None if self.future.is_none() => format!(
                "↑/↓ choose ({}/{}) · Enter run",
                self.selected + 1,
                self.choices.len()
            ),
            None => "Running…".into(),
        };
        format!("{label} · {text} · Esc cancel")
    }
}

impl Browser {
    fn command_row(&self) -> Option<(&Document, (usize, usize))> {
        let Screen::Outline(page) = self.screen()? else {
            return None;
        };
        let cursor = page.cursor.as_ref()?;
        if cursor.draft.is_some() || !cursor.inspections.is_empty() {
            return None;
        }
        Some((
            &page.document,
            page.selected_property_row(cursor)?.node_property?,
        ))
    }

    pub(super) fn choose_property_command(&mut self) {
        let Some((doc, (node, row))) = self.command_row() else {
            return;
        };
        let choices = doc.property_commands(node, row);
        self.closed_draft_message = None;
        self.confirmation = None;
        if choices.is_empty() {
            self.confirmation = Some((
                "No commands available for this property".into(),
                Instant::now(),
            ));
            return;
        }
        self.property_command = Some(Running {
            ready: Arc::new(CommandWake(AtomicBool::new(true))),
            choices,
            selected: 0,
            ui: Interaction::default(),
            future: None,
            input: String::new(),
            scroll: 0,
        });
    }

    pub(super) fn command_input(&mut self, event: KeyEvent, frame: &Paging) -> bool {
        let Some(mut run) = self.property_command.take() else {
            return false;
        };
        let key = event.code;
        let plain_press = event.kind == KeyEventKind::Press && event.modifiers.is_empty();
        if event.kind == KeyEventKind::Release
            || !(event.modifiers - KeyModifiers::SHIFT).is_empty()
        {
            self.property_command = Some(run);
            return true;
        }
        if key == KeyCode::Esc {
            run.ui.cancel();
            self.confirmation = Some(("Command cancelled".into(), Instant::now()));
            return true;
        }
        if matches!(key, KeyCode::PageUp | KeyCode::PageDown) {
            let first = frame.first_row.unwrap_or(run.scroll);
            run.scroll = if key == KeyCode::PageUp {
                first.saturating_sub(frame.page_height)
            } else if frame.more {
                first + frame.page_height
            } else {
                first
            };
        } else if run.future.is_none() {
            match key {
                KeyCode::Up => run.selected = run.selected.saturating_sub(1),
                KeyCode::Down => run.selected = (run.selected + 1).min(run.choices.len() - 1),
                KeyCode::Enter if !frame.more => {
                    let result = self
                        .command_row()
                        .ok_or(CommandError::Unavailable("Selection changed"))
                        .and_then(|(doc, pos)| {
                            doc.start_property_command(
                                pos,
                                &run.choices[run.selected],
                                None,
                                run.ui.clone(),
                            )
                        });
                    match result {
                        Ok(future) => run.future = Some(future),
                        Err(error) => {
                            self.closed_draft_message = Some(error.to_string());
                            return true;
                        }
                    }
                }
                _ => {}
            }
            run.scroll = 0;
        } else {
            match (run.ui.pending(), key) {
                (Some(Question::Prompt(_)), KeyCode::Char(c)) if !c.is_control() => {
                    run.input.push(c)
                }
                (Some(Question::Prompt(_)), KeyCode::Backspace) => {
                    run.input.pop();
                }
                (Some(Question::Prompt(_)), KeyCode::Enter) if !frame.more => run
                    .ui
                    .respond(Response::Input(std::mem::take(&mut run.input))),
                (Some(Question::Result(_)), KeyCode::Enter) if !frame.more => {
                    run.ui.respond(Response::Continue)
                }
                (Some(Question::Confirm(_)), KeyCode::Char('y')) if plain_press && !frame.more => {
                    run.ui.respond(Response::Confirmed(true))
                }
                (Some(Question::Review(_)), KeyCode::Char('y')) if plain_press && !frame.more => {
                    run.ui.respond(Response::Approved)
                }
                (Some(Question::Confirm(_)), KeyCode::Char('n')) => {
                    run.ui.respond(Response::Confirmed(false))
                }
                (Some(Question::Review(_)), KeyCode::Char('n')) => {
                    run.ui.cancel();
                    self.confirmation = Some(("Command cancelled".into(), Instant::now()));
                    return true;
                }
                _ => {}
            }
            run.scroll = 0;
        }
        self.property_command = Some(run);
        true
    }

    pub(super) fn poll_command(
        &mut self,
        submit: impl FnOnce(
            &EditTarget,
            &str,
            Weak<()>,
        ) -> io::Result<Receiver<io::Result<Option<String>>>>,
    ) -> bool {
        let Some(run) = self.property_command.as_mut() else {
            return false;
        };
        let Some(future) = &mut run.future else {
            return false;
        };
        if run.ui.waiting() || !run.ready.0.swap(false, Ordering::AcqRel) {
            return false;
        }
        let Poll::Ready(result) = future
            .as_mut()
            .poll(&mut Context::from_waker(&Waker::from(run.ready.clone())))
        else {
            return run.ui.waiting();
        };
        let command = run.choices[run.selected].clone();
        self.property_command = None;
        let result = result.map_err(io::Error::from).and_then(|candidate| {
            if !self.command_row().is_some_and(|(doc, (node, row))| {
                doc.property_commands(node, row).contains(&command)
            }) {
                return Err(io::Error::other("Property changed during command"));
            }
            let Target::Property { edit, .. } = command.into_target() else {
                return Err(io::Error::other("Select a property"));
            };
            self.submit_command(&edit, candidate, submit)
        });
        if let Err(error) = result {
            self.closed_draft_message = Some(error.to_string());
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_invocation_does_not_wake_or_answer_the_next_prompt() {
        let old = Interaction::default();
        let current = Interaction::default();
        let a = Arc::new(CommandWake(AtomicBool::new(false)));
        let b = Arc::new(CommandWake(AtomicBool::new(false)));
        let mut first = std::pin::pin!(old.prompt("first".into()));
        let mut second = std::pin::pin!(current.prompt("second".into()));
        fn poll(
            ready: &Arc<CommandWake>,
            question: Pin<&mut impl Future<Output = Result<String, CommandError>>>,
        ) -> Poll<Result<String, CommandError>> {
            question.poll(&mut Context::from_waker(&Waker::from(ready.clone())))
        }
        assert!(poll(&a, first.as_mut()).is_pending());
        old.cancel();
        assert!(a.0.load(Ordering::Acquire));
        assert!(poll(&b, second.as_mut()).is_pending());
        old.respond(Response::Input("late".into()));
        assert!(matches!(
            poll(&a, first.as_mut()),
            Poll::Ready(Err(CommandError::Cancelled))
        ));
        assert!(!b.0.load(Ordering::Acquire));
        assert!(current.waiting());
        current.respond(Response::Input("answer".into()));
        assert!(b.0.load(Ordering::Acquire));
        assert!(matches!(poll(&b,second.as_mut()),Poll::Ready(Ok(text)) if text=="answer"));
    }
}
