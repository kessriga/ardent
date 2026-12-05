use ardent_core::actions::{DraftProperty, PropertyBinding};
use crossterm::event::KeyCode;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) struct Arguments {
    pub values: Vec<String>,
    pub focus: usize,
    pub caret: usize,
    pub selected: bool,
}

impl Arguments {
    pub fn submit(&mut self, properties: &[DraftProperty]) -> Result<Vec<PropertyBinding>, String> {
        let mut bindings = Vec::new();
        for (index, (property, value)) in properties.iter().zip(&self.values).enumerate() {
            if value.is_empty() {
                continue;
            }
            if property
                .value_type
                .parse_allowed(value, property.allowed_values.as_deref())
                .is_none()
            {
                self.focus = index;
                self.caret = value.len();
                self.selected = true;
                return Err(format!(
                    "{} expects a permitted {:?} value",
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
            && let Some(index) = properties.iter().position(|p| p.required)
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
            _ => "",
        };
        self.values[self.focus].replace_range(selection, text);
        self.caret = start + text.len();
        self.selected = false;
    }
}
