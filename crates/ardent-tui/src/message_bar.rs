//! Edit a question or a command without moving the underlying selection.
mod tokens;

use std::{io, mem};

use ardent_core::commands::{Command, Target};
use ardent_core::tags::{TagDefinitions, ValueType};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;

use crate::command_menu::{self, Menu};
use crate::create::arguments::Arguments;
use crate::keymap::Context;
use crate::render::dropdown;
use crate::value_choices::ValueChoices;
use crate::{Browser, Document, Screen};
use tokens::{CompletionTarget, Tokens};

#[derive(PartialEq)]
pub(super) struct Selection {
    pub node: String,
    revision: String,
    pub property: Option<String>,
}

pub(super) struct Bar {
    pub input: Arguments,
    deferred: Option<KeyCode>,
    completing: CompletionTarget,
    target: Option<Selection>,
    previous_commands: Option<Vec<Command>>,
    highlight: Option<String>,
}

impl Bar {
    pub fn new() -> Self {
        Self {
            input: Arguments::text_field(),
            deferred: None,
            completing: CompletionTarget::Command,
            target: None,
            previous_commands: None,
            highlight: None,
        }
    }

    pub(super) fn replace_arguments(&mut self, values: &[String]) {
        Tokens::replace_arguments(&mut self.input, values);
    }

    pub(super) fn append_input(&mut self, name: &str, value: &str) {
        // Leave the caret on the original arguments so they can be corrected.
        let text = &mut self.input.values[0];
        text.push_str(" --");
        text.push_str(name);
        text.push(if value.starts_with("--") { '=' } else { ' ' });
        text.push_str(&Tokens::encode(value));
    }

    fn is_command(&self) -> bool {
        self.input.values[0].trim_start().starts_with('>')
    }
}

fn completions(
    target: &CompletionTarget,
    tokens: &Tokens,
    commands: &[Command],
    tags: &TagDefinitions,
) -> Option<ValueChoices> {
    if *target == CompletionTarget::Command {
        return Some(Menu::names(commands));
    }
    let command = tokens.command(commands).ok()?;
    let param = match (command.target(), target) {
        (Target::Create { choices, .. }, CompletionTarget::Argument(0)) => {
            let children = choices.iter().map(|c| c.child_type.clone()).collect();
            return Some(ValueChoices::from_values(ValueType::Tag, children, ""));
        }
        (Target::Create { choices, .. }, CompletionTarget::Value(name)) => {
            let child = tokens.child()?;
            let signature = choices.iter().find(|c| c.child_type == child)?;
            let field = signature
                .properties
                .iter()
                .find(|field| field.input() == Some(name.as_str()))?;
            return ValueChoices::for_creation_field(field, tags, "");
        }
        (Target::Create { choices, .. }, CompletionTarget::Flag { used }) => {
            let child = tokens.child()?;
            let signature = choices.iter().find(|c| c.child_type == child)?;
            let flags = signature
                .properties
                .iter()
                .filter_map(|field| field.input())
                .filter(|name| !used.iter().any(|key| key == *name))
                .map(|name| format!("--{name}"))
                .collect();
            return Some(ValueChoices::from_values(ValueType::String, flags, ""));
        }
        (Target::Workspace(offer), CompletionTarget::Argument(index)) => {
            offer.arguments.get(*index)?
        }
        (Target::Property { arguments, .. }, CompletionTarget::Argument(index)) => {
            arguments.get(*index)?
        }
        _ => return None,
    };
    ValueChoices::new(
        param.value_type,
        param.allowed_values.as_deref(),
        param.required,
        tags,
        "",
    )
}

impl Browser {
    pub(super) fn bar_selection(&self) -> Option<Selection> {
        let Screen::Outline(page) = self.screen()? else {
            return None;
        };
        let (node, property) = if self.context() == Context::Outline {
            (page.tree.selected, None)
        } else {
            let (doc, (node, row)) = self.command_row()?;
            (node, Some(doc.property_definition(node, row)?.0.to_owned()))
        };
        Some(Selection {
            node: page.document.outline.nodes.get(node)?.path.clone(),
            revision: page.document.action_revision.clone(),
            property,
        })
    }

    fn start_bar_lookup(&mut self) {
        let target = self.bar_selection();
        if let Some(bar) = &mut self.bar {
            bar.target = target;
            bar.completing = CompletionTarget::Command;
        }
        self.open_command_menu();
    }

    pub(super) fn restore_bar(&mut self, retry: Option<Bar>, error: String) {
        if let Some(bar) = retry
            && self.can_open_bar()
            && self.bar.is_none()
            && self.command_menu.is_none()
        {
            let current = bar.target.is_some() && bar.target == self.bar_selection();
            self.bar = Some(bar);
            if current {
                self.start_bar_lookup();
                self.update_completions();
            }
        }
        self.closed_draft_message = Some(error);
    }

    pub(super) fn can_open_bar(&self) -> bool {
        !self.is_single_file()
            && self.pending_action.is_none()
            && matches!(self.screen(), Some(Screen::Outline(page))
                if !page.document.is_declaration_catalog() && page.create.is_none() && page.tag_input.is_none())
            && (self.context() == Context::Outline
                || (self.command_row().is_some()
                    && self.property_cursor().is_some_and(|c| c.error.is_none())))
    }

    pub(super) fn in_command_line(&self) -> bool {
        self.bar.as_ref().is_some_and(Bar::is_command)
    }

    pub(super) fn command_hint(&self) -> Option<&'static str> {
        if !self.in_command_line() || self.closed_draft_message.is_some() {
            return None;
        }
        match &self.command_menu {
            Some(Menu::Loading(..)) => Some("Loading commands…"),
            Some(Menu::Ready { choices, .. })
                if self.show_key_hints && choices.value().is_some() =>
            {
                Some("↓/↑ choose · Tab complete · Enter run · Esc cancel")
            }
            _ => None,
        }
    }

    pub(super) fn row_menu(&self) -> Option<&Menu> {
        self.command_menu.as_ref().filter(|_| self.bar.is_none())
    }

    pub(super) fn refresh_menu(&mut self) {
        if !self.in_command_line() {
            self.dismiss_menu();
            return;
        }
        let current = self.bar_selection();
        let Some(bar) = &mut self.bar else { return };
        if current.is_none() || bar.target != current {
            self.invalidate_bar_command();
            return;
        }
        // A view can revoke an action without changing the source revision.
        match &mut self.command_menu {
            Some(Menu::Ready { commands, choices }) => {
                bar.previous_commands = Some(mem::take(commands));
                bar.highlight = choices.value().map(str::to_owned);
            }
            Some(Menu::Loading(..)) => {}
            None => return,
        }
        bar.completing = CompletionTarget::Command;
        bar.deferred = None;
        self.dismiss_menu();
        self.open_command_menu();
        self.update_completions();
    }

    fn invalidate_bar_command(&mut self) {
        self.dismiss_menu();
        if let Some(bar) = self.bar.as_mut().filter(|b| b.is_command()) {
            bar.deferred = None;
            self.closed_draft_message =
                Some("Selection refreshed. Reopen the command line.".into());
        }
    }

    pub(super) fn bar_key(
        &mut self,
        key: KeyEvent,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> bool {
        let Some(bar) = &mut self.bar else {
            return false;
        };
        let command = bar.is_command();
        let code = if command {
            command_menu::menu_key(key)
        } else {
            command_menu::text_key(key)
        };
        let Some(code) = code else { return true };
        match code {
            KeyCode::Esc => {
                self.bar = None;
                self.dismiss_menu();
                self.closed_draft_message = None;
            }
            KeyCode::Enter | KeyCode::Tab if command => self.command_key(code),
            KeyCode::Tab => self.resume_from_bar(),
            KeyCode::Enter if !bar.input.values[0].trim().is_empty() => {
                self.submit_bar_question(load)
            }
            KeyCode::Enter => {}
            KeyCode::Down | KeyCode::Up if command => {
                if let Some(Menu::Ready { choices, .. }) = &mut self.command_menu {
                    choices.navigate(code);
                }
            }
            _ => {
                bar.deferred = None;
                bar.highlight = None;
                let changed = bar.input.edit(code);
                let now = bar.is_command();
                if changed && (!command || self.command_menu.is_some() || !now) {
                    self.closed_draft_message = None;
                }
                if now && !command {
                    self.start_bar_lookup();
                } else if command && !now {
                    bar.previous_commands = None;
                    self.dismiss_menu();
                }
                if now {
                    self.update_completions();
                }
            }
        }
        true
    }

    pub(super) fn update_completions(&mut self) {
        let Some(bar) = &mut self.bar else { return };
        let Some(Menu::Ready { commands, choices }) = &mut self.command_menu else {
            return;
        };
        if let Some(previous) = bar.previous_commands.take()
            && previous != *commands
        {
            self.invalidate_bar_command();
            return;
        }
        let Some(Screen::Outline(page)) = self.opened.as_ref().map(|f| &f.screen) else {
            return;
        };
        let tokens = Tokens::parse(&bar.input);
        let completion = tokens.completion(&bar.input, commands);
        if completion.target != bar.completing {
            bar.completing = completion.target;
            **choices = completions(
                &bar.completing,
                &tokens,
                commands,
                &page.document.tag_definitions,
            )
            .unwrap_or_else(|| ValueChoices::from_values(ValueType::String, vec![], ""));
        }
        let query = completion.query;
        if choices.query() != query && !choices.values().is_empty() {
            choices.set_query(query);
            if query.is_empty() {
                choices.navigate(KeyCode::Home);
            }
        }
        if let Some(value) = bar.highlight.take() {
            choices.select_value(&value);
        }
        if let Some(code) = bar.deferred.take() {
            self.command_key(code);
        }
    }

    fn command_key(&mut self, code: KeyCode) {
        let selection = self.bar_selection();
        let Some(bar) = &mut self.bar else { return };
        let Some(menu) = &self.command_menu else {
            self.closed_draft_message
                .get_or_insert_with(|| "No commands available for this selection".into());
            return;
        };
        let Menu::Ready { commands, choices } = menu else {
            bar.deferred = Some(code);
            return;
        };
        let tokens = Tokens::parse(&bar.input);
        if code == KeyCode::Tab {
            let Some(index) = choices.selected_value_index() else {
                return;
            };
            let completion = tokens.completion(&bar.input, commands);
            let value = if completion.target == CompletionTarget::Command {
                commands[index].id().as_str()
            } else {
                &choices.values()[index]
            };
            completion.insert(&mut bar.input, value);
            self.closed_draft_message = None;
            self.update_completions();
            return;
        }
        if bar.target.is_none() || bar.target != selection {
            self.invalidate_bar_command();
            return;
        }
        if tokens.incomplete_name(commands) {
            return;
        }
        let result = tokens
            .invocation(commands)
            .and_then(|(command, args)| self.invoke_command(command, &args));
        match result {
            Ok(()) => {
                self.bar = None;
                self.dismiss_menu();
            }
            Err(error) => self.closed_draft_message = Some(error.to_string()),
        }
    }

    pub(super) fn draw_completions(&self, frame: &mut Frame<'_>, area: Rect) {
        let Some(menu @ Menu::Ready { choices, .. }) = &self.command_menu else {
            return;
        };
        let Some(selected) = choices
            .selected()
            .filter(|_| choices.selected_value_index().is_some())
        else {
            return;
        };
        if area.height < 2 {
            return;
        }
        let row = usize::from(area.height - 1);
        if self
            .bar
            .as_ref()
            .is_some_and(|bar| bar.completing == CompletionTarget::Command)
        {
            menu.draw(frame, area, row, 1, self.dropdown_visible_rows);
            return;
        }
        let rows = choices
            .suggestions()
            .map(|value| Line::raw(dropdown::label(value)));
        dropdown::draw(
            frame,
            area,
            row,
            1,
            rows,
            Some(selected),
            self.dropdown_visible_rows,
        );
    }
}
