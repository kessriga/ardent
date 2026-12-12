use ardent_core::config::PropertyEditor;
use crossterm::event::KeyCode;
use unicode_segmentation::UnicodeSegmentation;

use super::Draft;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Operator {
    Change,
    Delete,
    Replace,
}

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Standard,
    Normal(Option<Operator>),
    Insert,
}

impl Mode {
    pub(super) fn for_field(preset: PropertyEditor, text: &str) -> (Self, usize) {
        match preset {
            PropertyEditor::Standard => (Self::Standard, text.len()),
            PropertyEditor::Vim if text.is_empty() => (Self::Insert, 0),
            PropertyEditor::Vim => (Self::Normal(None), 0),
        }
    }
}

#[derive(PartialEq, Eq)]
enum WordClass {
    Space,
    Keyword,
    Punctuation,
}

fn class(glyph: &str) -> WordClass {
    match glyph.chars().next() {
        Some(c) if c.is_whitespace() => WordClass::Space,
        Some(c) if c.is_alphanumeric() || c == '_' => WordClass::Keyword,
        _ => WordClass::Punctuation,
    }
}

fn skip_spaces(text: &str) -> usize {
    text.grapheme_indices(true)
        .find(|(_, glyph)| class(glyph) != WordClass::Space)
        .map_or(text.len(), |(offset, _)| offset)
}

// Return the byte just past this keyword, punctuation or whitespace run.
fn run_end(text: &str) -> usize {
    let mut glyphs = text.grapheme_indices(true);
    let Some((_, first)) = glyphs.next() else {
        return 0;
    };
    let kind = class(first);
    glyphs
        .find(|(_, glyph)| class(glyph) != kind)
        .map_or(text.len(), |(offset, _)| offset)
}

fn previous_word(text: &str) -> usize {
    let mut glyphs = text
        .grapheme_indices(true)
        .rev()
        .skip_while(|(_, glyph)| class(glyph) == WordClass::Space);
    let Some((end, first)) = glyphs.next() else {
        return 0;
    };
    let kind = class(first);
    glyphs
        .take_while(|(_, glyph)| class(glyph) == kind)
        .last()
        .map_or(end, |(offset, _)| offset)
}

impl Draft {
    pub(super) fn edit(&mut self, key: KeyCode) {
        let Mode::Normal(operator) = self.mode else {
            self.type_key(key);
            return;
        };
        self.mode = Mode::Normal(None);
        if operator == Some(Operator::Replace) {
            if let KeyCode::Char(c) = key
                && !c.is_control()
            {
                self.replace_character(&c.to_string());
            }
            return;
        }
        if operator.is_none() && self.cursor_motion(key) {
            return;
        }
        let KeyCode::Char(command) = key else { return };
        match command {
            'w' | 'e' | 'b' => self.word_motion(command, operator),
            _ if operator.is_some() => {}
            'i' | 'I' | 'a' | 'A' => {
                let line = if self.multiline_name().is_some() {
                    self.line_at(self.caret)
                } else {
                    0..self.text.len()
                };
                self.caret = match command {
                    'I' => line.start + skip_spaces(&self.text[line.clone()]),
                    'a' => self.next().min(line.end),
                    'A' => line.end,
                    _ => self.caret,
                };
                self.mode = Mode::Insert;
            }
            'x' => self.replace_character(""),
            'r' => self.mode = Mode::Normal(Some(Operator::Replace)),
            'c' => self.mode = Mode::Normal(Some(Operator::Change)),
            'd' => self.mode = Mode::Normal(Some(Operator::Delete)),
            _ => {}
        }
    }

    fn replace_character(&mut self, replacement: &str) {
        let line = self.line_at(self.caret);
        if self.caret >= line.end {
            return;
        }
        let start = self.caret;
        self.text.replace_range(start..self.next(), replacement);
        self.repair_caret();
        // A replacement can join the preceding grapheme. Keep the Normal cursor on a character.
        if self.caret > start
            || (self.caret > line.start && self.caret == self.line_at(self.caret).end)
        {
            self.caret = self.previous();
        }
    }

    fn cursor_motion(&mut self, key: KeyCode) -> bool {
        let line = self.line_at(self.caret);
        match key {
            KeyCode::Char('h') | KeyCode::Left => self.caret = self.previous().max(line.start),
            KeyCode::Char('l') | KeyCode::Right => self.caret = self.next().min(line.end),
            KeyCode::Char('j') | KeyCode::Down if self.multiline_name().is_some() => {
                self.move_on_lines(KeyCode::Down)
            }
            KeyCode::Char('k') | KeyCode::Up if self.multiline_name().is_some() => {
                self.move_on_lines(KeyCode::Up)
            }
            _ => return false,
        }
        let line = self.line_at(self.caret);
        if self.caret == line.end && !line.is_empty() {
            self.caret = self.previous();
        }
        true
    }

    // In Insert and operator-pending modes, Escape completes a mode transition.
    pub(super) fn discard_on_escape(&mut self) -> bool {
        match self.mode {
            Mode::Standard | Mode::Normal(None) => return true,
            Mode::Insert if self.multiline_name().is_some() => {
                self.caret = self.previous().max(self.line_at(self.caret).start);
            }
            Mode::Insert => self.caret = self.previous(),
            Mode::Normal(Some(_)) => {}
        }
        self.mode = Mode::Normal(None);
        false
    }

    fn word_motion(&mut self, motion: char, operator: Option<Operator>) {
        let tail = &self.text[self.caret..];
        let end = match motion {
            'b' => previous_word(&self.text[..self.caret]),
            'w' => {
                let end = run_end(tail);
                let on_word = tail
                    .graphemes(true)
                    .next()
                    .is_some_and(|g| class(g) != WordClass::Space);
                if operator == Some(Operator::Change) && on_word {
                    self.caret + end
                } else {
                    self.caret + end + skip_spaces(&tail[end..])
                }
            }
            // e skips the current character and includes the final character of its target word.
            _ => {
                let next = self.next();
                let start = next + skip_spaces(&self.text[next..]);
                start + run_end(&self.text[start..])
            }
        };
        if let Some(operator) = operator {
            let start = end.min(self.caret);
            self.text.replace_range(start..end.max(self.caret), "");
            self.caret = start;
            self.repair_caret();
            if operator == Operator::Change {
                self.mode = Mode::Insert;
                return;
            }
        } else {
            self.caret = end;
            if motion == 'e' {
                self.caret = self.previous();
            }
        }
        if self.caret == self.text.len() {
            self.caret = self.previous();
        }
    }
}
