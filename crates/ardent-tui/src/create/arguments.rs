use std::collections::BTreeSet;

use crate::render;
use crate::value_choices::ValueChoices;
use ardent_core::actions::{DraftProperty, PropertyBinding};
use ardent_core::tags::TagDefinitions;
use crossterm::event::KeyCode;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use unicode_segmentation::UnicodeSegmentation;

pub(crate) struct Arguments {
    pub values: Vec<String>,
    pub focus: usize,
    pub caret: usize,
    pub selected: bool,
    pub choices: Vec<Option<ValueChoices>>,
}

impl Arguments {
    pub fn resolve_choices(&mut self, properties: &[DraftProperty], tags: &TagDefinitions) {
        self.choices = properties
            .iter()
            .zip(&self.values)
            .map(|(property, value)| {
                if property.value_type.item_type().is_some() {
                    return None;
                }
                ValueChoices::new(
                    property.value_type,
                    property.allowed_values.as_deref(),
                    property.required,
                    tags,
                    value,
                )
            })
            .collect();
    }

    pub fn choose(&mut self) -> bool {
        let Some(choice) = self.choices.get(self.focus).and_then(Option::as_ref) else {
            return true;
        };
        let Some(value) = choice.value() else {
            return false;
        };
        self.values[self.focus] = value.to_owned();
        self.caret = value.len();
        self.selected = false;
        true
    }

    pub fn submit(
        &mut self,
        properties: &[DraftProperty],
        include: impl Fn(&DraftProperty) -> bool,
    ) -> Result<Vec<PropertyBinding>, String> {
        let mut bindings = Vec::new();
        for (index, (property, value)) in properties.iter().zip(&self.values).enumerate() {
            if value.is_empty() || !include(property) {
                continue;
            }
            if property.parse_value(value).is_none() {
                self.focus = index;
                self.caret = value.len();
                self.selected = true;
                return Err(format!(
                    "{} expects a permitted {} value",
                    property.label(),
                    property.value_type
                ));
            }
            bindings.push(PropertyBinding {
                owner: property.owner.clone(),
                declaration: property.declaration.clone(),
                value: value.clone(),
            });
        }
        if bindings.is_empty()
            && let Some(index) = properties.iter().position(|p| p.required && include(p))
        {
            self.focus = index;
            self.caret = 0;
            self.selected = false;
            return Err(format!("{} is required", properties[index].label()));
        }
        Ok(bindings)
    }

    /// Return whether text changed so the draft can clear its validation message.
    pub fn edit(&mut self, key: KeyCode) -> bool {
        if self.values.is_empty() {
            return false;
        }
        if let Some(Some(choices)) = self.choices.get_mut(self.focus) {
            if choices.navigate(key) {
                return self.choose();
            }
            if !matches!(key, KeyCode::Tab | KeyCode::BackTab)
                || (!choices.prefix().is_empty() && choices.value().is_none())
            {
                return false;
            }
        }
        match key {
            KeyCode::Tab | KeyCode::Down | KeyCode::BackTab | KeyCode::Up => {
                let count = self.values.len();
                let step = if matches!(key, KeyCode::BackTab | KeyCode::Up) {
                    count - 1
                } else {
                    1
                };
                self.focus = (self.focus + step) % count;
                self.caret = self.values[self.focus].len();
            }
            KeyCode::Home => self.caret = 0,
            KeyCode::End => self.caret = self.values[self.focus].len(),
            KeyCode::Left => self.caret = self.previous(),
            KeyCode::Right => self.caret = self.next(),
            KeyCode::Backspace | KeyCode::Delete | KeyCode::Char(_) => {
                self.replace(key);
                return true;
            }
            _ => return false,
        }
        self.selected = false;
        false
    }

    pub(super) fn focused_row(&self) -> usize {
        let extra_lines = self
            .values
            .iter()
            .take(self.focus + 1)
            .enumerate()
            .filter(|(i, _)| self.choices.get(*i).is_none_or(Option::is_none))
            .map(|(i, value)| {
                let text = if i == self.focus {
                    &value[..self.caret]
                } else {
                    value
                };
                text.bytes().filter(|b| *b == b'\n').count()
            })
            .sum::<usize>();
        self.focus + extra_lines
    }

    pub(super) fn insert_newline(&mut self) {
        self.replace(KeyCode::Enter);
    }

    fn previous(&self) -> usize {
        self.values[self.focus][..self.caret]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        self.caret
            + self.values[self.focus][self.caret..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }

    fn replace(&mut self, key: KeyCode) {
        let selection = if self.selected {
            0..self.values[self.focus].len()
        } else {
            match key {
                KeyCode::Backspace => self.previous()..self.caret,
                KeyCode::Delete => self.caret..self.next(),
                _ => self.caret..self.caret,
            }
        };
        let start = selection.start;
        let mut bytes = [0; 4];
        let text = match key {
            KeyCode::Char(c) if !c.is_control() => c.encode_utf8(&mut bytes),
            KeyCode::Enter => "\n",
            _ => "",
        };
        self.values[self.focus].replace_range(selection, text);
        self.caret = start + text.len();
        self.selected = false;
    }
}

pub(super) fn value_preview(
    prefix: &str,
    value: &str,
    focused: bool,
    orphans: &BTreeSet<String>,
) -> Line<'static> {
    let mut line = if focused {
        None
    } else {
        render::reference_preview_line(value, orphans)
    }
    .unwrap_or_else(|| Line::raw(render::printable(value)));
    line.spans.insert(0, Span::raw(prefix.to_owned()));
    line
}

/// Render each logical line while keeping the editable byte offset on its own row.
pub(super) fn value_lines(
    label: String,
    value: &str,
    caret: Option<usize>,
    selected: bool,
    width: usize,
    orphans: &BTreeSet<String>,
) -> Vec<Line<'static>> {
    let mut start = 0;
    let mut rows = Vec::new();
    for (index, line) in value.split('\n').enumerate() {
        let prefix = if index == 0 {
            label.clone()
        } else {
            "    ".to_owned()
        };
        let end = start + line.len();
        let row = if selected {
            Line::from(vec![
                Span::raw(prefix),
                Span::styled(render::printable(line), Modifier::REVERSED),
            ])
        } else if let Some(caret) = caret.filter(|offset| (start..=end).contains(offset)) {
            render::editable_line(prefix, line, caret - start, width, |text, _| {
                Line::from(text)
            })
        } else {
            value_preview(&prefix, line, false, orphans)
        };
        rows.push(row);
        start = end + 1;
    }
    rows
}
