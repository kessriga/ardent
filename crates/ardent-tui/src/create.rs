//! An unsaved child row belongs to the revision on which the reader began the edit.

use std::io;

use ardent_core::actions::CreateSignature;
use ardent_core::structure;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier};
use ratatui::text::{Line, Span};
mod arguments;
mod worker;
use arguments::Arguments;
pub(super) use worker::Pending;
use worker::{Operation, Response};

use crate::{Action, Browser, Document, Screen, render};

pub(super) struct Draft {
    parent: String,
    revision: String,
    types: Vec<CreateSignature>,
    chosen: usize,
    step: Step,
    error: Option<String>,
}

enum Step {
    Type,
    Fields(Arguments),
}

impl Draft {
    fn new(parent: String, revision: String, types: Vec<CreateSignature>) -> Self {
        let mut draft = Self {
            parent,
            revision,
            types,
            chosen: 0,
            step: Step::Type,
            error: None,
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
                    let mut line = Line::from(format!("{lead}{kind}  Enter to create"));
                    self.append_error(&mut line);
                    return vec![line];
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
                        let mut line = if *selected {
                            Line::from(vec![
                                Span::raw(label),
                                Span::styled(value.clone(), Modifier::REVERSED),
                            ])
                        } else {
                            render::editable_line(label, value, *caret, width, |text, _| {
                                Line::from(text)
                            })
                        };
                        self.append_error(&mut line);
                        line
                    })
                    .collect()
            }
        }
    }

    fn append_error(&self, line: &mut Line<'static>) {
        if let Some(message) = &self.error {
            line.spans.push(Span::styled(
                format!("  {}", render::printable(message)),
                Color::Red,
            ));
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
                    Err(message) => self.error = Some(message),
                }
            }
            Step::Fields(fields) => {
                if fields.edit(event.code) {
                    self.error = None;
                }
            }
        }
        None
    }
}

impl Browser {
    pub(super) fn start_create(&mut self) {
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen) else {
            return;
        };
        let parent = page.document.outline.nodes[page.tree.selected].path.clone();
        let revision = structure::content_hash(&page.document.bytes);
        self.start_action(parent, revision, Operation::List);
    }

    pub(super) fn create_key(&mut self, event: KeyEvent) -> bool {
        if let Some(pending) = &mut self.pending_action {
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
        match Pending::start(service.clone(), parent, revision, op) {
            Ok(pending) => {
                self.pending_action = Some(pending);
                self.closed_draft_message = None;
            }
            Err(error) => self.closed_draft_message = Some(error.to_string()),
        }
    }

    pub(super) fn poll_actions(&mut self, load: &impl Fn(&str) -> io::Result<Document>) -> bool {
        if self
            .pending_action
            .as_ref()
            .is_none_or(|pending| !pending.finished())
        {
            return false;
        }
        self.finish_action(load);
        true
    }

    fn finish_action(&mut self, load: &impl Fn(&str) -> io::Result<Document>) {
        let Some(mut pending) = self.pending_action.take() else {
            return;
        };
        let outcome = pending.join();
        if pending.cancelled() {
            return;
        }
        let page = self
            .opened
            .as_mut()
            .and_then(|file| match &mut file.screen {
                Screen::Outline(page) => Some(page),
                Screen::Unavailable { previous, .. } => previous.as_mut(),
            });
        match outcome {
            Ok(Response::Types(types)) => {
                let Some(page) = page else { return };
                let node = &page.document.outline.nodes[page.tree.selected];
                if types.is_empty()
                    || self.focus != crate::Focus::Outline
                    || node.path != pending.parent
                    || structure::content_hash(&page.document.bytes) != pending.revision
                {
                    return;
                }
                page.create = Some(Box::new(Draft::new(
                    pending.parent.clone(),
                    pending.revision.clone(),
                    types,
                )));
                page.tree.navigate(Action::Unfold);
                for key in std::mem::take(&mut pending.input) {
                    self.create_key(key);
                }
            }
            Ok(Response::Created(created)) => {
                let still_open = page.is_some_and(|page| {
                    if !page
                        .document
                        .outline
                        .nodes
                        .iter()
                        .any(|node| node.path == pending.parent)
                    {
                        return false;
                    }
                    page.create = None;
                    page.created_path = Some(created.node_path);
                    true
                });
                if let Some(error) = created.refresh_error {
                    self.closed_draft_message =
                        Some(format!("Child created. Refresh failed: {error}"));
                } else if still_open && let Some(file) = self.opened.take() {
                    self.reload(file, None, load);
                }
            }
            Err(error) => {
                if !pending.listing()
                    && let Some(draft) = page.and_then(|page| page.create.as_mut())
                {
                    draft.error = Some(error.to_string());
                    if let Step::Fields(fields) = &mut draft.step {
                        fields.selected = true;
                    }
                } else {
                    self.closed_draft_message = Some(error.to_string());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
