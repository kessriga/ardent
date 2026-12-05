//! An unsaved child row belongs to the revision on which the reader began the edit.

use std::io;
use std::time::Instant;

use ardent_core::actions::CreateSignature;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
pub(super) mod arguments;
mod worker;
use arguments::Arguments;
pub(super) use worker::Pending;
use worker::{Operation, Response};

use crate::{Action, Browser, Document, Screen, render};

pub(super) struct RefreshFailure {
    pub(super) scroll: usize,
    node_path: String,
    pub(super) error: String,
}

pub(super) struct Draft {
    parent: String,
    revision: String,
    types: Vec<CreateSignature>,
    chosen: usize,
    step: Step,
    pub(super) error: Option<String>,
    pub(super) error_scroll: usize,
}

enum Step {
    Type,
    Fields(Arguments),
}

impl Draft {
    pub(super) fn new(parent: String, revision: String, types: Vec<CreateSignature>) -> Self {
        let mut draft = Self {
            parent,
            revision,
            types,
            chosen: 0,
            step: Step::Type,
            error: None,
            error_scroll: 0,
        };
        if draft.types.len() == 1 {
            draft.choose();
        }
        draft
    }

    fn choose(&mut self) {
        let signature = &self.types[self.chosen];
        self.step = Step::Fields(Arguments {
            values: vec![String::new(); signature.arguments.len()],
            focus: signature
                .arguments
                .iter()
                .position(|a| a.required)
                .unwrap_or(0),
            caret: 0,
            selected: false,
        });
    }

    pub(super) fn focused_row(&self) -> usize {
        match &self.step {
            Step::Type => self.chosen,
            Step::Fields(fields) => fields.focus,
        }
    }

    pub(super) fn argument_help(&self) -> Option<String> {
        let Step::Fields(fields) = &self.step else {
            return None;
        };
        if !fields.values.get(fields.focus)?.is_empty() {
            return None;
        }
        let signature = self.types.get(self.chosen)?;
        let argument = signature.arguments.get(fields.focus)?;
        let requirement = if argument.required {
            "required"
        } else {
            "optional"
        };
        let mut help = format!(
            "@create-node {}  {} ({:?}, {requirement})",
            signature.child_type, argument.name, argument.value_type
        );
        if let Some(description) = &argument.description {
            help.push_str(" — ");
            help.push_str(description);
        }
        if let Some(constraint) = &argument.constraint {
            help.push_str(" — ");
            help.push_str(constraint);
        }
        Some(help)
    }

    pub(super) fn lines(&self, indent: usize, width: usize) -> Vec<Line<'static>> {
        let lead = format!("{}+ ", " ".repeat(indent));
        match &self.step {
            Step::Type => self
                .types
                .iter()
                .map(|kind| Line::from(format!("{lead}{}", render::printable(&kind.child_type))))
                .collect(),
            Step::Fields(Arguments {
                values,
                focus,
                caret,
                selected,
            }) => {
                let signature = &self.types[self.chosen];
                let kind = render::printable(&signature.child_type);
                if values.is_empty() {
                    return vec![Line::from(format!("{lead}{kind}  Enter to create"))];
                }
                signature
                    .arguments
                    .iter()
                    .zip(values)
                    .enumerate()
                    .map(|(i, (arg, value))| {
                        let label = format!("{lead}{kind}  {}: ", render::printable(&arg.name));
                        if *focus != i {
                            return Line::from(label + value);
                        }
                        if *selected {
                            Line::from(vec![
                                Span::raw(label),
                                Span::styled(value.clone(), Modifier::REVERSED),
                            ])
                        } else {
                            render::editable_line(label, value, *caret, width, |text, _| {
                                Line::from(text)
                            })
                        }
                    })
                    .collect()
            }
        }
    }

    /// Return the positional arguments once the reader submits all required fields.
    fn key(&mut self, event: KeyEvent) -> Option<Vec<String>> {
        let modifiers = event.modifiers - KeyModifiers::SHIFT;
        let altgr = modifiers == (KeyModifiers::CONTROL | KeyModifiers::ALT)
            && matches!(event.code, KeyCode::Char(_));
        if !(modifiers.is_empty() || altgr) {
            return None;
        }
        let signature = &self.types[self.chosen];
        match &mut self.step {
            Step::Type => match event.code {
                KeyCode::Up | KeyCode::BackTab => self.chosen = self.chosen.saturating_sub(1),
                KeyCode::Down | KeyCode::Tab => {
                    self.chosen = (self.chosen + 1).min(self.types.len() - 1)
                }
                KeyCode::Enter => self.choose(),
                _ => {}
            },
            Step::Fields(fields) if event.code == KeyCode::Enter => {
                match fields.submit(signature) {
                    Ok(args) => return Some(args),
                    Err(message) => {
                        self.error = Some(message);
                        self.error_scroll = 0;
                    }
                }
            }
            Step::Fields(fields) => {
                if fields.edit(event.code) {
                    self.error = None;
                    self.error_scroll = 0;
                }
            }
        }
        None
    }
}

pub(super) enum Pick {
    ChildType(String),
    Property(String),
}

impl Browser {
    pub(super) fn start_picked_action(&mut self, node: String, revision: String, choice: Pick) {
        self.start_action(node, revision, Operation::Pick(choice));
    }

    pub(super) fn start_create(&mut self) {
        if let Some(failure) = self
            .open_path()
            .and_then(|path| self.refresh_failures.get(path))
        {
            let selected = match self.screen() {
                Some(Screen::Outline(page)) => {
                    Some(page.document.outline.nodes[page.tree.selected].path.clone())
                }
                _ => None,
            };
            self.start_action(
                failure.node_path.clone(),
                String::new(),
                Operation::Refresh { selected },
            );
            return;
        }
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen) else {
            return;
        };
        let parent = page.document.outline.nodes[page.tree.selected].path.clone();
        let revision = page.document.action_revision.clone();
        self.start_action(parent, revision, Operation::List);
    }

    pub(super) fn create_key(&mut self, event: KeyEvent, frame: &render::Paging) -> bool {
        if let Some(pending) = &mut self.pending_action {
            if pending.refreshing() {
                return false;
            }
            if event.code == KeyCode::Esc && event.modifiers.is_empty() && pending.cancel() {
                if let Some(Screen::Outline(page)) =
                    self.opened.as_mut().map(|file| &mut file.screen)
                {
                    page.create = None;
                }
                return true;
            }
            if !pending.cancelled() {
                if pending.listing() {
                    pending.input.push(event);
                }
                return true;
            }
        }
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen) else {
            return false;
        };
        let Some(draft) = &mut page.create else {
            return false;
        };
        if event.code == KeyCode::Esc && event.modifiers.is_empty() {
            page.create = None;
            return true;
        }
        if draft.error.is_some() && event.modifiers.is_empty() {
            match event.code {
                KeyCode::PageUp => {
                    draft.error_scroll = draft.error_scroll.saturating_sub(frame.page_height);
                    return true;
                }
                KeyCode::PageDown if frame.more => {
                    draft.error_scroll = draft.error_scroll.saturating_add(frame.page_height);
                    return true;
                }
                _ => {}
            }
        }
        let Some(arguments) = draft.key(event) else {
            return true;
        };
        let kind = draft.types[draft.chosen].child_type.clone();
        let parent = draft.parent.clone();
        let revision = draft.revision.clone();
        self.start_action(parent, revision, Operation::Create { kind, arguments });
        true
    }

    fn start_action(&mut self, parent: String, revision: String, op: Operation) {
        let Some(service) = &self.actions else { return };
        if self.pending_action.is_some() {
            return;
        }
        let Some(file) = self.open_path().map(str::to_owned) else {
            return;
        };
        match Pending::start(service.clone(), file, parent, revision, op) {
            Ok(pending) => {
                self.pending_action = Some(pending);
                self.confirmation = None;
                self.closed_draft_message = None;
            }
            Err(error) => self.closed_draft_message = Some(error.to_string()),
        }
    }

    pub(super) fn poll_actions(
        &mut self,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> Option<Vec<KeyEvent>> {
        if self
            .pending_action
            .as_ref()
            .is_none_or(|pending| !pending.finished())
        {
            return None;
        }
        Some(self.finish_action(load))
    }

    fn finish_action(&mut self, load: &impl Fn(&str) -> io::Result<Document>) -> Vec<KeyEvent> {
        let Some(mut pending) = self.pending_action.take() else {
            return Vec::new();
        };
        let outcome = pending.join();
        if pending.cancelled() {
            return Vec::new();
        }
        let same_file = self.open_path() == Some(pending.file.as_str());
        let showing_outline = matches!(self.screen(), Some(Screen::Outline(_)));
        let page =
            self.opened
                .as_mut()
                .filter(|_| same_file)
                .and_then(|file| match &mut file.screen {
                    Screen::Outline(page) => Some(page),
                    Screen::Unavailable { previous, .. } => previous.as_mut(),
                });
        let same_target = showing_outline
            && pending.listing()
            && self.focus == crate::Focus::Outline
            && page.as_ref().is_some_and(|page| {
                page.document.outline.nodes[page.tree.selected].path == pending.parent
                    && page.document.action_revision.clone() == pending.revision
            });
        match outcome {
            Ok(Response::Types(types)) => {
                let Some(page) = page.filter(|_| same_target) else {
                    return Vec::new();
                };
                if types.is_empty() {
                    return std::mem::take(&mut pending.input);
                }
                page.create = Some(Box::new(Draft::new(
                    pending.parent.clone(),
                    pending.revision.clone(),
                    types,
                )));
                page.tree.navigate(Action::Unfold);
                for key in std::mem::take(&mut pending.input) {
                    self.create_key(key, &render::Paging::default());
                }
            }
            Ok(Response::Property(declaration)) => {
                if let Some(page) = page.filter(|_| same_target) {
                    if page.edit_source_choice(&declaration, self.property_editor) {
                        return std::mem::take(&mut pending.input);
                    }
                    self.closed_draft_message = Some(
                        "The selected property is no longer available. Reopen the action list."
                            .into(),
                    );
                }
            }
            Ok(Response::Created(created)) => {
                if let Some(page) = page {
                    page.create = None;
                }
                if let Some(error) = created.refresh_error {
                    self.refresh_failures.insert(
                        pending.file.clone(),
                        RefreshFailure {
                            scroll: 0,
                            node_path: created.node_path,
                            error,
                        },
                    );
                } else if same_file {
                    self.show_created(created.node_path, load);
                }
            }
            Ok(Response::Refreshed { selected }) => {
                let still_selecting = self.focus == crate::Focus::Outline
                    && page.is_none_or(|page| {
                        page.cursor.is_none()
                            && selected.as_ref().is_none_or(|path| {
                                *path == page.document.outline.nodes[page.tree.selected].path
                            })
                    });
                if let Some(failure) = self.refresh_failures.remove(&pending.file)
                    && same_file
                {
                    if still_selecting {
                        self.show_created(failure.node_path, load);
                    } else if let Some(file) = self.opened.take() {
                        self.reload(file, None, load);
                    }
                }
            }
            Err(error) if pending.refreshing() => {
                if let Some(failure) = self.refresh_failures.get_mut(&pending.file) {
                    failure.error = error.to_string();
                    failure.scroll = 0;
                }
            }
            Err(error) => {
                if !pending.listing()
                    && let Some(draft) = page.and_then(|page| page.create.as_mut())
                {
                    draft.error = Some(error.to_string());
                    draft.error_scroll = 0;
                    if let Step::Fields(fields) = &mut draft.step {
                        fields.selected = true;
                    }
                } else {
                    self.closed_draft_message = Some(error.to_string());
                    if same_target && pending.replays_unavailable_input() {
                        return std::mem::take(&mut pending.input);
                    }
                }
            }
        }
        Vec::new()
    }

    fn show_created(&mut self, path: String, load: &impl Fn(&str) -> io::Result<Document>) {
        let Some(file) = self.opened.take() else {
            return;
        };
        self.reload(file, None, load);
        if !self.message_hold.is_zero() {
            self.confirmation = Some((format!("Created {path}"), Instant::now()));
        }
        if let Some(file) = &mut self.opened {
            let page = match &mut file.screen {
                Screen::Outline(page) => Some(page),
                Screen::Unavailable { previous, .. } => previous.as_mut(),
            };
            if let Some(page) = page {
                page.select_created(path);
            }
        }
    }
}

#[cfg(test)]
mod tests;
