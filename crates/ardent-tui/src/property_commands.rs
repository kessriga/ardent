//! Resolve commands on concrete property rows. The editor owns publication and refresh.
use std::io;
use std::pin::Pin;
use std::sync::{Weak, mpsc::Receiver};
use std::task::{Context, Poll, Waker};
use std::time::Instant;

use ardent_core::commands::{Command, Interaction, NodeCommands, Question, Target};
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::ValueType;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::render::Paging;
use crate::{Browser, Document, Screen};

pub type CommandFuture = Pin<Box<dyn Future<Output = io::Result<String>> + Send>>;
pub type RunCommand = dyn Fn(String, String, Interaction) -> CommandFuture + Send + Sync;

impl Document {
    pub fn node_commands(&self, node: usize) -> Option<NodeCommands> {
        let selected = self.outline.nodes.get(node)?;
        let tags = self.tags.get(&node).map_or(&[][..], Vec::as_slice);
        Some(NodeCommands::new(
            &selected.path,
            &self.action_revision,
            &self.tag_definitions,
            &selected.type_tag,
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
                let revision = provider.commands.get(id.as_str())?;
                let mut edit = edit.clone();
                edit.kind = EditKind::Command {
                    id: id.clone(),
                    revision: self.action_revision.clone(),
                    provider: revision.clone(),
                    declaration: declaration.into(),
                    kind,
                    writer: Box::new(edit.kind),
                };
                Some(Command {
                    id,
                    title,
                    revision: self.action_revision.clone(),
                    target: Target::Property {
                        declaration: declaration.into(),
                        kind,
                        edit: Box::new(edit),
                    },
                })
            })
            .collect()
    }

    /// Recheck the original selection even when invoked without the picker.
    pub fn prepare_property_command(
        &self,
        position: (usize, usize),
        command: &Command,
        ui: Interaction,
    ) -> io::Result<CommandFuture> {
        let Target::Property {
            kind: ValueType::Plugin(name),
            edit,
            ..
        } = &command.target
        else {
            return Err(io::Error::other("Select a property"));
        };
        if !self
            .property_commands(position.0, position.1)
            .contains(command)
        {
            return Err(io::Error::other("Command unavailable or property changed"));
        }
        let run = self
            .value_types
            .get(name.as_str())
            .and_then(|p| p.run_command.as_ref())
            .ok_or_else(|| io::Error::other("Command provider unavailable"))?;
        Ok(run(command.id.as_str().into(), edit.original.clone(), ui))
    }
}

pub(super) struct Running {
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
        let label = format!("{} {}", command.id, command.title);
        let text = match self.ui.pending() {
            Some(Question::Prompt(prompt)) => format!("{prompt:?}  {}▏ · Enter submit", self.input),
            Some(Question::Result(result)) => format!("{result:?} · Enter continue"),
            Some(Question::Confirm(message)) => format!("{message:?} · y/n"),
            Some(Question::Review(candidate)) => {
                let Target::Property {
                    edit, declaration, ..
                } = &command.target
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
                        .ok_or_else(|| io::Error::other("Selection changed"))
                        .and_then(|(doc, pos)| {
                            doc.prepare_property_command(
                                pos,
                                &run.choices[run.selected],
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
                (Some(Question::Prompt(_) | Question::Result(_)), KeyCode::Enter)
                    if !frame.more =>
                {
                    run.ui.respond(std::mem::take(&mut run.input))
                }
                (Some(Question::Confirm(_) | Question::Review(_)), KeyCode::Char('y'))
                    if plain_press && !frame.more =>
                {
                    run.ui.respond("yes".into())
                }
                (Some(Question::Confirm(_)), KeyCode::Char('n')) => run.ui.respond("no".into()),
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
        if run.ui.waiting() {
            return false;
        }
        let Poll::Ready(result) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        else {
            return run.ui.waiting();
        };
        let command = run.choices[run.selected].clone();
        self.property_command = None;
        let result = result.and_then(|candidate| {
            if !self.command_row().is_some_and(|(doc, (node, row))| {
                doc.property_commands(node, row).contains(&command)
            }) {
                return Err(io::Error::other("Property changed during command"));
            }
            let Target::Property { edit, .. } = command.target else {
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
