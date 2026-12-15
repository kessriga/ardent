//! Resolve commands on concrete property rows. The editor owns publication and refresh.
use std::pin::Pin;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::sync::{Weak, mpsc::Receiver};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Instant;
use std::{io, mem, slice};

use ardent_core::commands::{
    Command, CommandError, Interaction, NodeCommands, Question, Response, Target,
};
use ardent_core::properties::{EditKind, EditTarget, SaveResult};
use ardent_core::tags::ValueType;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::command_menu;
use crate::message_bar::Bar;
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
        if let Target::Property {
            arguments: params, ..
        } = command.target()
            && params.len() != arguments.len()
        {
            return Err(CommandError::Arguments(format!(
                "Invalid arguments for {}",
                command.id()
            )));
        }
        self.start_property_command(position, command, arguments, ui)
    }

    fn start_property_command(
        &self,
        position: (usize, usize),
        command: &Command,
        supplied: &[String],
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
        command_menu::validate_arguments(arguments, supplied)?;
        if arguments.len() == supplied.len() {
            return Ok(run(id, text, supplied.to_vec(), ui));
        }
        let missing = arguments[supplied.len()..].to_vec();
        let mut values = supplied.to_vec();
        Ok(Box::pin(async move {
            for arg in &missing {
                let value = ui
                    .prompt(format!("{} ({})", arg.name, arg.value_type.type_name()))
                    .await?;
                command_menu::validate_arguments(slice::from_ref(arg), slice::from_ref(&value))?;
                values.push(value);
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
    command: Command,
    retry: Option<Bar>,
    ui: Interaction,
    future: CommandFuture,
    input: String,
    pub scroll: usize,
}

impl Running {
    pub fn status(&self) -> String {
        let command = &self.command;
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
            None => "Running…".into(),
        };
        format!("{label} · {text} · Esc cancel")
    }
}

impl Browser {
    pub(super) fn command_row(&self) -> Option<(&Document, (usize, usize))> {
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

    pub(super) fn run_property_command(
        &mut self,
        command: Command,
        values: &[String],
    ) -> Result<(), CommandError> {
        let (doc, position) = self
            .command_row()
            .ok_or(CommandError::Unavailable("Selection changed"))?;
        let ui = Interaction::default();
        let future = doc.start_property_command(position, &command, values, ui.clone())?;
        self.property_command = Some(Running {
            ready: Arc::new(CommandWake(AtomicBool::new(true))),
            command,
            retry: self.bar.take(),
            ui,
            future,
            input: String::new(),
            scroll: 0,
        });
        Ok(())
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
        } else {
            match (run.ui.pending(), key) {
                (Some(Question::Prompt(_)), KeyCode::Char(c)) if !c.is_control() => {
                    run.input.push(c)
                }
                (Some(Question::Prompt(_)), KeyCode::Backspace) => {
                    run.input.pop();
                }
                (Some(Question::Prompt(_)), KeyCode::Enter) if !frame.more => {
                    run.ui.respond(Response::Input(mem::take(&mut run.input)))
                }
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
        submit: impl FnOnce(&EditTarget, &str, Weak<()>) -> io::Result<Receiver<SaveResult>>,
    ) -> bool {
        let Some(run) = self.property_command.as_mut() else {
            return false;
        };
        if run.ui.waiting() || !run.ready.0.swap(false, Ordering::AcqRel) {
            return false;
        }
        let Poll::Ready(result) = run
            .future
            .as_mut()
            .poll(&mut Context::from_waker(&Waker::from(run.ready.clone())))
        else {
            return run.ui.waiting();
        };
        let command = run.command.clone();
        let mut retry = run.retry.take();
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
            self.submit_command(&edit, candidate, &mut retry, submit)
        });
        if let Err(error) = result {
            self.restore_bar(retry, error.to_string());
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::ValuePresentation;
    use crate::tests::{editing_document, files};
    use ardent_core::commands::PropertyCommand;
    use ardent_core::properties::SaveError;
    use ardent_core::tags::{FormatTag, PropertyDefinition};
    use crossterm::event::KeyCode::{Char, Down, Enter, Tab};
    use std::sync::mpsc;

    fn date_document(_: &str) -> io::Result<Document> {
        let mut doc = editing_document("2028-02-28")?;
        let mut day = FormatTag::value_type(Some("calendar.day-property".into()), vec![], &[]);
        day.value_plugin = Some("calendar".into());
        let id = "calendar.nextDate";
        let property = FormatTag {
            type_tag: Some("system.property".into()),
            value_plugin: Some("calendar".into()),
            is_node: false,
            commands: [(id.into(), "Next date".into())].into(),
            ..Default::default()
        };
        doc.tag_definitions.extend_format_metadata(
            [
                ("calendar.Day".into(), day),
                ("calendar.day-property".into(), property),
            ]
            .into(),
        );
        doc.declarations.insert((1, 2), "issue.due".into());
        doc.property_definitions.insert(
            "issue.due".into(),
            PropertyDefinition::new("calendar.Day", true),
        );
        doc.value_types.insert(
            "calendar.Day".into(),
            ValuePresentation {
                commands: [(
                    id.into(),
                    PropertyCommand {
                        revision: "v1".into(),
                        arguments: vec![],
                    },
                )]
                .into(),
                run_command: Some(Arc::new(|_, _, _, _| {
                    Box::pin(async { Ok("2028-02-29".into()) })
                })),
                values: [("2028-02-28".into(), Default::default())].into(),
                ..Default::default()
            },
        );
        Ok(doc)
    }

    #[test]
    fn only_rejected_property_writes_restore_the_command() {
        for rejected in [true, false] {
            let mut browser = Browser::new(files(None));
            browser.enter(&date_document);
            for key in [Down, Tab, Down]
                .into_iter()
                .chain(":>nextDate".chars().map(Char))
                .chain([Enter])
            {
                browser.key(key, 12, false, &date_document);
            }
            let (tx, rx) = mpsc::channel();
            assert!(browser.poll_command(|_, value, _| {
                assert_eq!(value, "2028-02-29");
                Ok(rx)
            }));
            assert!(browser.bar_input().is_none());
            let error = if rejected {
                SaveError::Rejected(io::Error::other("Permission denied"))
            } else {
                SaveError::Sync {
                    node_path: "notes.md".into(),
                    error: "Sync failed".into(),
                }
            };
            tx.send(Err(error)).expect("pending save");
            assert!(browser.poll_save(&date_document));
            if rejected {
                assert_eq!(
                    browser.bar_input().expect("editable command").values[0],
                    ">nextDate"
                );
                assert_eq!(
                    browser.closed_draft_message.as_deref(),
                    Some("Permission denied")
                );
            } else {
                assert!(browser.bar_input().is_none());
                assert!(
                    browser
                        .property_cursor()
                        .and_then(|c| c.error.as_deref())
                        .is_some_and(|e| e.contains("retry sync"))
                );
            }
        }
    }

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
