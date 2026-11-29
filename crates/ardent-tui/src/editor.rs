//! Select a property's display row while retaining its stored identity across document reloads.

use std::io;

use ardent_core::properties::EditTarget;
use crossterm::event::KeyCode;
use unicode_segmentation::UnicodeSegmentation;

use crate::{Browser, Document, Focus, Page, Screen};

#[derive(Default)]
pub(super) struct PropertyCursor {
    pub row: usize,
    pub draft: Option<Draft>,
    pub error: Option<String>,
    pub error_scroll: usize,
}

pub(super) struct Draft {
    pub text: String,
    pub caret: usize,
    target: EditTarget,
}

impl Draft {
    fn new(target: &EditTarget) -> Self {
        Self {
            text: target.original.clone(),
            caret: target.original.len(),
            target: target.clone(),
        }
    }

    fn previous(&self) -> usize {
        self.text[..self.caret]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        self.text[self.caret..]
            .graphemes(true)
            .next()
            .map_or(self.caret, |g| self.caret + g.len())
    }

    fn type_key(&mut self, key: KeyCode) {
        match key {
            KeyCode::Left => self.caret = self.previous(),
            KeyCode::Right => self.caret = self.next(),
            KeyCode::Home => self.caret = 0,
            KeyCode::End => self.caret = self.text.len(),
            KeyCode::Backspace => {
                let start = self.previous();
                self.text.replace_range(start..self.caret, "");
                self.caret = start;
            }
            KeyCode::Delete => self.text.replace_range(self.caret..self.next(), ""),
            KeyCode::Char(c) if !c.is_control() => {
                self.text.insert(self.caret, c);
                self.caret += c.len_utf8();
            }
            _ => {}
        }
    }
}

impl Page {
    pub(super) fn row_target(&self, row: usize) -> Option<&EditTarget> {
        let (index, _) = self.visible_properties(self.tree.selected).nth(row)?;
        self.document.edits.get(&(self.tree.selected, index))
    }

    pub(super) fn restore_cursor(&mut self, previous: &mut Page) {
        let Some(mut cursor) = previous.cursor.take() else {
            return;
        };
        let selected = self.tree.selected;
        let old_target = previous.row_target(cursor.row);
        if let Some(target) = old_target {
            let row = self.visible_properties(selected).position(|(index, _)| {
                self.document
                    .edits
                    .get(&(selected, index))
                    .is_some_and(|new| {
                        new.file == target.file
                            && new.node == target.node
                            && new.plugin == target.plugin
                            && new.entry == target.entry
                            && new.field == target.field
                    })
            });
            if let Some(row) = row {
                cursor.row = row;
            } else {
                cursor.draft = None;
                cursor.error = Some("The selected field is no longer available.".into());
                cursor.error_scroll = 0;
            }
        }
        cursor.row = cursor
            .row
            .min(self.visible_properties(selected).count().saturating_sub(1));
        self.cursor = Some(cursor);
    }
}

impl Browser {
    pub(super) fn property_cursor(&self) -> Option<&PropertyCursor> {
        match self.screen()? {
            Screen::Outline(page) if self.focus == Focus::Document => page.cursor.as_ref(),
            _ => None,
        }
    }

    pub(super) fn typing(&self) -> bool {
        self.property_cursor().is_some_and(|c| c.draft.is_some())
    }

    pub(super) fn edit_key(
        &mut self,
        key: KeyCode,
        load: &impl Fn(&str) -> io::Result<Document>,
        save: &impl Fn(&EditTarget, &str) -> io::Result<()>,
    ) -> bool {
        if self.focus != Focus::Document {
            return false;
        }
        let Some(file) = &mut self.opened else {
            return false;
        };
        let Screen::Outline(page) = &mut file.screen else {
            return false;
        };
        let node = page.tree.selected;
        let Some(mut cursor) = page.cursor.take() else {
            if key != KeyCode::Char('e') {
                return false;
            }
            if !page.tree.properties_open(node) {
                page.tree.navigate(KeyCode::Tab);
            }
            page.cursor = Some(PropertyCursor::default());
            return true;
        };
        if cursor.error.is_some() && matches!(key, KeyCode::PageUp | KeyCode::PageDown) {
            page.cursor = Some(cursor);
            return false;
        }
        if let Some(draft) = &mut cursor.draft {
            match key {
                KeyCode::Enter => match save(&draft.target, &draft.text) {
                    Ok(()) => {
                        cursor.draft = None;
                        cursor.error = None;
                        page.cursor = Some(cursor);
                        let opened = self.opened.take();
                        if let Some(mut file) = opened {
                            file.screen = Screen::load(&file.path, None, load, Some(file.screen));
                            self.opened = Some(file);
                        }
                        return true;
                    }
                    Err(error) => {
                        cursor.error_scroll = 0;
                        cursor.error = Some(error.to_string());
                    }
                },
                KeyCode::Esc => {
                    cursor.draft = None;
                    cursor.error = None;
                }
                key => draft.type_key(key),
            }
        } else {
            cursor.error = None;
            match key {
                KeyCode::Up => cursor.row = cursor.row.saturating_sub(1),
                KeyCode::Down => {
                    let last = page.visible_properties(node).count().saturating_sub(1);
                    cursor.row = cursor.row.saturating_add(1).min(last);
                }
                KeyCode::Char('e') => cursor.draft = page.row_target(cursor.row).map(Draft::new),
                KeyCode::Esc => return true,
                _ => {}
            }
        }
        page.cursor = Some(cursor);
        true
    }
}
