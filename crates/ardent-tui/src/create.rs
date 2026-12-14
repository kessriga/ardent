//! An unsaved child row belongs to the revision on which the reader began the edit.

use std::collections::BTreeSet;
use std::io;
use std::sync::Arc;
use std::time::Instant;

use ardent_core::actions::{
    ActionId, ActionPreview, CreateSignature, DraftProperty, MoveDirection, PreviewRequest,
    PropertyBinding, SiblingPlacement,
};
use ardent_core::commands::{Command, Target};
use ardent_core::tags::{ActionVerb, TagDefinitions, ValueType};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::{Line, Span};
pub(super) mod arguments;
mod worker;
use arguments::Arguments;
pub(super) use worker::Pending;
use worker::{DraftCommand, Operation, Response};

use crate::tree::OpenRows;
use crate::value_choices::{self, ValueChoices};
use crate::{Action, Browser, Document, SavedSelection, Screen, render};

pub(super) struct RefreshFailure {
    open: Option<OpenRows>,
    pub(super) verb: ActionVerb,
    pub(super) scroll: usize,
    node_path: String,
    pub(super) error: String,
}

pub(super) struct Draft {
    parent: String,
    revision: String,
    command: Option<Arc<Command>>,
    types: Vec<CreateSignature>,
    chosen: usize,
    step: Step,
    request: PreviewRequest,
    initial_scope: Option<String>,
    seen_properties: Vec<DraftProperty>,
    pub(super) error: Option<String>,
    pub(super) status_scroll: usize,
}

enum Step {
    Type(ValueChoices),
    Fields(Vec<DraftProperty>, Arguments),
    Ready {
        node_path: String,
        digest: String,
        review: String,
        row: usize,
    },
}

fn create_request(child_type: &str) -> PreviewRequest {
    PreviewRequest {
        verb: ActionId::CreateNode,
        arguments: vec![child_type.to_owned()],
        initialization: Vec::new(),
        scope: None,
    }
}

impl Draft {
    fn new(
        parent: String,
        revision: String,
        types: Vec<CreateSignature>,
        definitions: &TagDefinitions,
    ) -> Self {
        let request = create_request(&types[0].child_type);
        let type_choices = ValueChoices::from_values(
            ValueType::Tag,
            types.iter().map(|kind| kind.child_type.clone()).collect(),
            &types[0].child_type,
        )
        .with_declarations(definitions);
        Self {
            parent,
            revision,
            types,
            command: None,
            chosen: 0,
            step: Step::Type(type_choices),
            request,
            initial_scope: None,
            seen_properties: Vec::new(),
            error: None,
            status_scroll: 0,
        }
    }

    fn receive(&mut self, request: PreviewRequest, preview: ActionPreview, tags: &TagDefinitions) {
        self.request = request;
        self.error = None;
        self.status_scroll = 0;
        self.step = match preview {
            ActionPreview::Outstanding { scope, properties } => {
                self.initial_scope.get_or_insert_with(|| scope.clone());
                self.request.scope = Some(scope);
                for property in &properties {
                    if let Some(previous) = self.seen_properties.iter_mut().find(|previous| {
                        previous.owner == property.owner
                            && previous.declaration == property.declaration
                    }) {
                        previous.clone_from(property);
                    } else {
                        self.seen_properties.push(property.clone());
                    }
                }
                let mut fields = Arguments {
                    values: vec![String::new(); properties.len()],
                    focus: properties.iter().position(|p| p.required).unwrap_or(0),
                    caret: 0,
                    selected: false,
                    choices: Vec::new(),
                };
                fields.resolve_choices(&properties, tags);
                Step::Fields(properties, fields)
            }
            ActionPreview::Complete {
                node_path,
                digest,
                replacements,
                moves,
            } => Step::Ready {
                node_path,
                review: crate::replacement_review::lines(&replacements, &moves).join("\n"),
                digest,
                row: 0,
            },
        };
    }

    fn correct_fields(&mut self, tags: &TagDefinitions) {
        let Step::Fields(properties, fields) = &mut self.step else {
            return;
        };
        if !self.request.initialization.is_empty() {
            // A whole-source syntax check can reject a value supplied in an earlier round.
            let prior = &self.request.initialization;
            let mut combined = Vec::new();
            let mut values = Vec::new();
            for property in &self.seen_properties {
                let value = properties
                    .iter()
                    .position(|p| {
                        p.owner == property.owner && p.declaration == property.declaration
                    })
                    .and_then(|index| fields.values.get(index))
                    .or_else(|| {
                        prior
                            .iter()
                            .find(|b| matches_field(b, property))
                            .map(|b| &b.value)
                    });
                if let Some(value) = value {
                    combined.push(property.clone());
                    values.push(value.clone());
                }
            }
            *properties = combined;
            fields.values = values;
            fields.focus = 0;
            fields.caret = fields.values.first().map_or(0, String::len);
        }
        fields.resolve_choices(properties, tags);
        fields.selected = true;
    }

    pub(super) fn value_choices(&self) -> Option<&ValueChoices> {
        match &self.step {
            Step::Type(choices) => Some(choices),
            Step::Fields(_, fields) => fields.choices.get(fields.focus)?.as_ref(),
            Step::Ready { .. } => None,
        }
    }

    pub(super) fn focused_row(&self) -> usize {
        match &self.step {
            Step::Type(_) => 0,
            Step::Fields(_, fields) => 1 + fields.focused_row(),
            Step::Ready { row, .. } => *row,
        }
    }

    pub(super) fn replacement_review(&self) -> Option<&str> {
        match &self.step {
            Step::Ready { review, .. } if !review.is_empty() => Some(review),
            _ => None,
        }
    }

    pub(super) fn argument_help(&self) -> Option<String> {
        if matches!(self.step, Step::Type(_)) {
            return Some(
                "type to filter · Ctrl+j/k or ↑/↓ choose · Enter select · Esc cancel".into(),
            );
        }
        if matches!(self.step, Step::Ready { .. }) && !self.request.initialization.is_empty() {
            return Some("↑/↓ review values · Enter create · Esc cancel".into());
        }
        let Step::Fields(properties, fields) = &self.step else {
            return None;
        };
        let signature = self.types.get(self.chosen)?;
        let argument = properties.get(fields.focus)?;
        if argument.description.is_none()
            && argument.constraint.is_none()
            && argument.allowed_values.is_none()
            && !fields.values.get(fields.focus)?.is_empty()
        {
            return None;
        }
        let requirement = if argument.required {
            "required"
        } else {
            "optional"
        };
        let mut help = format!(
            "@create-node {}  {} ({}, {requirement})",
            signature.child_type,
            argument.declaration,
            argument.value_type.type_name()
        );
        if self.value_choices().is_some() {
            help.push_str(" — Ctrl+j/k or ↑/↓ choose · Enter preview · Tab next field");
        } else if argument.value_type.item_type().is_some() {
            help.push_str(" — enter a JSON array");
        } else if argument.value_type == ValueType::String {
            help.push_str(" — Alt+Enter newline");
        }
        if let Some(description) = &argument.description {
            help.push_str(" — ");
            help.push_str(description);
        }
        if let Some(values) = &argument.allowed_values {
            let choices = values
                .iter()
                .filter_map(|value| argument.value_type.choice_kind().display(value))
                .collect::<Vec<_>>();
            help.push_str(" — allowed: ");
            help.push_str(&crate::render::list_label(choices.iter()));
        }
        if let Some(constraint) = &argument.constraint {
            help.push_str(" — ");
            help.push_str(constraint);
        }
        Some(help)
    }

    pub(super) fn lines(
        &self,
        indent: usize,
        width: usize,
        orphans: &BTreeSet<String>,
    ) -> Vec<Line<'static>> {
        let lead = " ".repeat(indent);
        let property_lead = format!("{lead}  {} ", render::PROPERTY_MARKER);
        match &self.step {
            Step::Type(choices) => vec![Line::from(vec![
                Span::raw(format!("{lead}child-type: ")),
                Span::raw(choices.field_label()),
            ])],
            Step::Ready { node_path, row, .. } => {
                let mut rows = vec![Line::from(format!(
                    "{lead}{}  Enter to create",
                    render::printable(node_path)
                ))];
                for binding in &self.request.initialization {
                    let declaration = render::printable(&binding.declaration);
                    let label = if binding.owner == "." {
                        format!("{property_lead}{declaration}: ")
                    } else {
                        format!(
                            "{property_lead}{} / {declaration}: ",
                            render::printable(&binding.owner)
                        )
                    };
                    for (i, line) in binding.value.split('\n').enumerate() {
                        let prefix = if i == 0 { label.as_str() } else { "    " };
                        rows.push(arguments::value_preview(
                            prefix,
                            line,
                            rows.len() == *row,
                            orphans,
                        ));
                    }
                }
                rows
            }
            Step::Fields(properties, fields) => {
                let kind = render::printable(&self.types[self.chosen].child_type);
                let mut rows = vec![Line::from(format!("{lead}{kind}"))];
                rows.extend(properties.iter().zip(&fields.values).enumerate().flat_map(
                    |(i, (property, value))| {
                        let label =
                            format!("{property_lead}{}: ", render::printable(&property.label()));
                        let focused = i == fields.focus;
                        if let Some(Some(choices)) = fields.choices.get(i) {
                            let mut line = if focused {
                                Line::raw(choices.field_label())
                            } else {
                                (!value.is_empty())
                                    .then_some(value.as_str())
                                    .map(|value| {
                                        render::dropdown::choice_line(
                                            choices, value, focused, orphans,
                                        )
                                    })
                                    .unwrap_or_default()
                            };
                            line.spans.insert(0, Span::raw(label));
                            return vec![line];
                        }
                        arguments::value_lines(
                            label,
                            value,
                            focused.then_some(fields.caret),
                            focused && fields.selected,
                            width,
                            orphans,
                        )
                    },
                ));
                rows
            }
        }
    }

    fn draft_command(&self) -> Option<DraftCommand> {
        self.command.as_ref().map(|command| DraftCommand {
            command: command.clone(),
            fields: self.seen_properties.clone(),
        })
    }

    fn key(&mut self, event: KeyEvent) -> Option<Operation> {
        let event = if self.value_choices().is_some() {
            value_choices::navigation_key(event).map_or(event, KeyEvent::from)
        } else {
            event
        };
        let modifiers = event.modifiers - KeyModifiers::SHIFT;
        let altgr = modifiers == (KeyModifiers::CONTROL | KeyModifiers::ALT)
            && matches!(event.code, KeyCode::Char(_));
        if modifiers == KeyModifiers::ALT && event.code == KeyCode::Enter {
            if self.value_choices().is_some() {
                return None;
            }
            if let Step::Fields(properties, fields) = &mut self.step
                && properties
                    .get(fields.focus)
                    .is_some_and(|property| property.value_type == ValueType::String)
            {
                fields.insert_newline();
                if self.error.take().is_some() {
                    self.status_scroll = 0;
                }
            }
            return None;
        }
        if !(modifiers.is_empty() || altgr) {
            return None;
        }
        let signature = &self.types[self.chosen];
        match &mut self.step {
            Step::Type(choices) => match event.code {
                KeyCode::Enter | KeyCode::Right => {
                    self.chosen = choices.selected_value_index()?;
                    let child = choices.value()?;
                    let request = match &self.command {
                        Some(command) => match command.request(&[child.to_owned()]) {
                            Ok(request) => request,
                            Err(error) => {
                                self.error = Some(error.to_string());
                                return None;
                            }
                        },
                        None => create_request(child),
                    };
                    return Some(Operation::Preview(request, self.draft_command()));
                }
                KeyCode::Tab => {
                    choices.navigate(KeyCode::Down);
                }
                KeyCode::BackTab => {
                    choices.navigate(KeyCode::Up);
                }
                key => {
                    choices.navigate(key);
                }
            },
            Step::Ready { digest, row, .. } => match event.code {
                KeyCode::Up => *row = row.saturating_sub(1),
                KeyCode::Down => {
                    let last = self
                        .request
                        .initialization
                        .iter()
                        .map(|b| b.value.split('\n').count())
                        .sum();
                    *row = (*row + 1).min(last);
                }
                KeyCode::Enter => {
                    return Some(Operation::Create {
                        digest: digest.clone(),
                        request: self.request.clone(),
                        command: self.draft_command(),
                    });
                }
                _ => {}
            },
            Step::Fields(properties, fields) if event.code == KeyCode::Enter => {
                if !fields.choose() {
                    self.error = Some("No allowed values for this field".into());
                    self.status_scroll = 0;
                    return None;
                }
                let mut request = self.request.clone();
                let changes_source = request.scope != self.initial_scope
                    && properties
                        .iter()
                        .zip(&fields.values)
                        .any(|(property, value)| {
                            !property.stored
                                && self
                                    .request
                                    .initialization
                                    .iter()
                                    .find(|b| matches_field(b, property))
                                    .map_or("", |b| b.value.as_str())
                                    != value
                        });
                let relevant = |property: &DraftProperty| {
                    !changes_source
                        || signature.properties.iter().any(|p| {
                            p.owner == property.owner && p.declaration == property.declaration
                        })
                };
                match fields.submit(properties, relevant) {
                    Ok(values) => {
                        request.initialization.retain(|binding| {
                            !properties.iter().any(|p| matches_field(binding, p))
                        });
                        if changes_source {
                            request.scope.clone_from(&self.initial_scope);
                            request.initialization.retain(|binding| {
                                signature
                                    .properties
                                    .iter()
                                    .any(|p| matches_field(binding, p))
                            });
                        }
                        request.initialization.extend(values);
                        return Some(Operation::Preview(request, self.draft_command()));
                    }
                    Err(message) => {
                        self.error = Some(message);
                        self.status_scroll = 0;
                    }
                }
            }
            Step::Fields(_, fields) => {
                let previous_focus = fields.focus;
                let cleared_error = fields.edit(event.code) && self.error.take().is_some();
                if cleared_error || (fields.focus != previous_focus && self.error.is_none()) {
                    self.status_scroll = 0;
                }
            }
        }
        None
    }
}

fn matches_field(binding: &PropertyBinding, property: &DraftProperty) -> bool {
    binding.owner == property.owner && binding.declaration == property.declaration
}

pub(super) enum Pick {
    ChildType(String),
    Property(String),
}

impl Browser {
    pub(super) fn start_picked_action(&mut self, node: String, revision: String, choice: Pick) {
        self.start_action(node, revision, Operation::Pick(choice));
    }

    pub(super) fn move_adjacent(&mut self, direction: MoveDirection) {
        if self.retry_committed_action() {
            return;
        }
        let Some(Screen::Outline(page)) = self.screen() else {
            return;
        };
        let Some(sibling) = page.tree.adjacent_sibling(direction) else {
            return;
        };
        let nodes = &page.document.outline.nodes;
        self.start_move(
            nodes[page.tree.selected].path.clone(),
            page.document.action_revision.clone(),
            SiblingPlacement {
                direction,
                sibling: nodes[sibling].path.clone(),
            },
        );
    }

    pub(super) fn start_move(
        &mut self,
        node: String,
        revision: String,
        placement: SiblingPlacement,
    ) {
        if self.actions.is_none() {
            self.closed_draft_message = Some("Source actions are unavailable.".into());
            return;
        }
        let Some(Screen::Outline(page)) = self.screen() else {
            return;
        };
        let open = page.tree.open_rows(&page.document.outline);
        self.start_action(node, revision, Operation::Move(placement, open));
    }

    fn retry_committed_action(&mut self) -> bool {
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
            return true;
        }
        false
    }

    pub(super) fn create_from_menu(&mut self, command: Command) {
        let Some(Screen::Outline(page)) = self.screen() else {
            return;
        };
        let Target::Create { node, .. } = command.target() else {
            return;
        };
        self.start_action(
            node.clone(),
            page.document.action_revision.clone(),
            Operation::Selected(Box::new(command)),
        );
    }

    pub(super) fn start_create(&mut self) {
        if self.retry_committed_action() {
            return;
        }
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen) else {
            return;
        };
        let parent = page.document.outline.nodes[page.tree.selected].path.clone();
        let revision = page.document.action_revision.clone();
        let Some(commands) = page.document.node_commands(page.tree.selected) else {
            return;
        };
        self.start_action(parent, revision, Operation::List(commands));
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
                if pending.listing()
                    || (pending.moving()
                        && matches!(
                            self.keymap.resolve(crate::keymap::Context::Outline, event),
                            Some(Action::MoveSiblingUp | Action::MoveSiblingDown)
                        ))
                {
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
        let dismiss_type = matches!(draft.step, Step::Type(_)) && event.code == KeyCode::Left;
        if event.modifiers.is_empty() && (event.code == KeyCode::Esc || dismiss_type) {
            page.create = None;
            return true;
        }
        if event.modifiers.is_empty() {
            let start = frame.first_row.unwrap_or(draft.status_scroll);
            match event.code {
                KeyCode::PageUp => {
                    draft.status_scroll = start.saturating_sub(frame.page_height);
                    return true;
                }
                KeyCode::PageDown if frame.more => {
                    draft.status_scroll = start.saturating_add(frame.page_height);
                    return true;
                }
                _ => {}
            }
        }
        let Some(operation) = draft.key(event) else {
            return true;
        };
        let parent = draft.parent.clone();
        let revision = draft.revision.clone();
        self.start_action(parent, revision, operation);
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
            && self.focus == crate::Focus::Outline
            && page.as_ref().is_some_and(|page| {
                page.document.outline.nodes[page.tree.selected].path == pending.parent
                    && page.document.action_revision == pending.revision
            });
        match outcome {
            Ok(Response::Types(types, preview, command)) => {
                let Some(page) = page.filter(|_| same_target) else {
                    return Vec::new();
                };
                if types.is_empty() {
                    return std::mem::take(&mut pending.input);
                }
                let mut draft = Draft::new(
                    pending.parent.clone(),
                    pending.revision.clone(),
                    types,
                    &page.document.tag_definitions,
                );
                draft.command = command;
                if let Some((request, preview)) = preview {
                    draft.receive(request, preview, &page.document.tag_definitions);
                    page.tree.navigate(Action::Unfold);
                }
                let ready = matches!(draft.step, Step::Ready { .. });
                page.create = Some(Box::new(draft));
                if !ready {
                    self.replay_draft_input(&mut pending);
                }
            }
            Ok(Response::Preview(request, preview)) => {
                if same_target
                    && let Some(page) = page
                    && let Some(draft) = page.create.as_mut()
                {
                    page.tree.navigate(Action::Unfold);
                    draft.receive(request, preview, &page.document.tag_definitions);
                    if matches!(draft.step, Step::Fields(..)) {
                        self.replay_draft_input(&mut pending);
                    }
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
            Ok(Response::Created(created, open)) => {
                let verb = if pending.moving() {
                    ActionVerb::MoveNode
                } else {
                    ActionVerb::CreateNode
                };
                if let Some(page) = page {
                    page.create = None;
                }
                if let Some(error) = created.refresh_error {
                    self.refresh_failures.insert(
                        pending.file.clone(),
                        RefreshFailure {
                            open,
                            verb,
                            scroll: 0,
                            node_path: created.node_path,
                            error,
                        },
                    );
                } else if same_file {
                    self.show_written(created.node_path, verb, open, load);
                    if pending.moving() {
                        return std::mem::take(&mut pending.input);
                    }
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
                        self.show_written(failure.node_path, failure.verb, failure.open, load);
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
                if (!pending.listing() || pending.previewing())
                    && let Some(page) = page
                    && let Some(draft) = page.create.as_mut()
                {
                    draft.error = Some(error.to_string());
                    draft.status_scroll = 0;
                    draft.correct_fields(&page.document.tag_definitions);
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

    fn replay_draft_input(&mut self, pending: &mut Pending) {
        for key in std::mem::take(&mut pending.input) {
            self.create_key(key, &render::Paging::default());
        }
    }

    fn show_written(
        &mut self,
        path: String,
        verb: ActionVerb,
        open: Option<OpenRows>,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) {
        let Some(mut file) = self.opened.take() else {
            return;
        };
        let page = match &mut file.screen {
            Screen::Outline(page) => Some(page),
            Screen::Unavailable { previous, .. } => previous.as_mut(),
        };
        if let Some(page) = page {
            // The resulting node path and expanded rows belong to the new revision.
            page.saved_selection = Some(SavedSelection {
                node: path.clone(),
                property: None,
                moved_rows: open,
            });
        }
        self.reload(file, None, load);
        if !self.message_hold.is_zero() {
            let label = if verb == ActionVerb::MoveNode {
                "Moved"
            } else {
                "Created"
            };
            self.confirmation = Some((format!("{label} {path}"), Instant::now()));
        }
    }
}

#[cfg(test)]
mod tests;
