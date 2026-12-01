//! Wrap and measure the same graphemes that Ratatui draws.

use std::cell::RefCell;

use ratatui::buffer::CellWidth;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn glyph(grapheme: &str, width: usize) -> (&str, usize) {
    let symbol = match grapheme {
        "\t" => " ",
        control if control.starts_with(char::is_control) => "�",
        other => other,
    };
    let cells = usize::from(symbol.cell_width());
    if cells > width {
        ("�", 1)
    } else {
        (symbol, cells)
    }
}

#[derive(Clone, Copy)]
pub(in crate::render) struct Row<'a> {
    pub start: usize,
    pub text: &'a str,
    width: usize,
}

impl Row<'_> {
    fn cells(self) -> impl Iterator<Item = (usize, usize)> {
        let mut column = 0;
        self.text
            .grapheme_indices(true)
            .filter_map(move |(offset, grapheme)| {
                let cells = glyph(grapheme, self.width).1;
                let position = (self.start + offset, column);
                column += cells;
                (cells != 0).then_some(position)
            })
    }

    pub fn at_column(self, column: usize) -> usize {
        self.cells()
            .take_while(|&(_, x)| x <= column)
            .last()
            .map_or(self.start, |(byte, _)| byte)
    }

    pub fn column(self, offset: usize) -> usize {
        self.cells()
            .take_while(|&(byte, _)| byte <= offset)
            .last()
            .map_or(0, |(_, x)| x)
    }

    pub(in crate::render) fn styled(
        self,
        style_at: &mut impl FnMut(usize) -> Style,
    ) -> Line<'static> {
        let mut line = Line::default();
        for (offset, grapheme) in self.text.grapheme_indices(true) {
            let (symbol, cells) = glyph(grapheme, self.width);
            let style = style_at(self.start + offset);
            if let Some(last) = line.spans.last_mut()
                && (cells == 0 || last.style == style)
            {
                last.content.to_mut().push_str(symbol);
            } else {
                line.spans.push(Span::styled(symbol.to_owned(), style));
            }
        }
        line
    }
}

pub(super) fn rows(text: &str, width: usize, indent: usize) -> impl Iterator<Item = Row<'_>> {
    let mut graphemes = text.grapheme_indices(true).peekable();
    std::iter::from_fn(move || {
        if width == 0 {
            return None;
        }
        let start = graphemes.peek()?.0;
        let mut end = start;
        let mut used = 0;
        while let Some(&(offset, grapheme)) = graphemes.peek() {
            if matches!(grapheme, "\n" | "\r\n") {
                graphemes.next();
                // Only a physical newline starts a new indentation prefix. Soft wraps keep their spaces.
                for _ in 0..indent {
                    if graphemes
                        .next_if(|(_, g)| matches!(*g, " " | "\t"))
                        .is_none()
                    {
                        break;
                    }
                }
                break;
            }
            let cells = glyph(grapheme, width).1;
            if used + cells > width {
                break;
            }
            graphemes.next();
            used += cells;
            end = offset + grapheme.len();
        }
        Some(Row {
            start,
            text: &text[start..end],
            width,
        })
    })
}

// A checkpoint every 64 wrapped rows bounds both the rescan and index memory on narrow terminals.
const ROW_INTERVAL: usize = 64;

#[derive(Default)]
pub(in crate::render) struct RowIndex {
    pub(super) indent: usize,
    width: usize,
    checkpoints: Vec<usize>,
}

#[derive(Clone, Copy)]
pub(super) enum Position {
    Row(usize),
    Byte(usize),
}

impl RowIndex {
    fn checkpoint(&mut self, width: usize, position: Position) -> (usize, usize) {
        if self.width != width {
            self.checkpoints.clear();
            self.width = width;
        }
        let block = match position {
            Position::Row(row) => (row / ROW_INTERVAL).min(self.checkpoints.len()),
            Position::Byte(byte) => self.checkpoints.partition_point(|&start| start <= byte),
        };
        let offset = block.checked_sub(1).map_or(0, |i| self.checkpoints[i]);
        (block * ROW_INTERVAL, offset)
    }
}

pub(super) fn indexed_rows<'a>(
    index: &RefCell<RowIndex>,
    text: &'a str,
    width: usize,
    position: Position,
) -> impl Iterator<Item = (usize, Row<'a>)> {
    let (first, offset) = index.borrow_mut().checkpoint(width, position);
    rows(&text[offset..], width, index.borrow().indent)
        .enumerate()
        .map(move |(i, mut row)| {
            row.start += offset;
            let number = first + i;
            if number != 0 && number.is_multiple_of(ROW_INTERVAL) {
                let mut index = index.borrow_mut();
                if number / ROW_INTERVAL == index.checkpoints.len() + 1 {
                    index.checkpoints.push(row.start);
                }
            }
            (number, row)
        })
}

pub(in crate::render) fn visible_rows<'a>(
    index: &'a RefCell<RowIndex>,
    text: &'a str,
    width: usize,
    start: usize,
) -> impl Iterator<Item = Row<'a>> {
    indexed_rows(index, text, width, Position::Row(start))
        .skip_while(move |(number, _)| *number < start)
        .map(|(_, row)| row)
}

pub(in crate::render) fn styled_rows<'a>(
    text: &'a str,
    width: usize,
    mut style_at: impl FnMut(usize) -> Style + 'a,
) -> impl Iterator<Item = Line<'static>> + 'a {
    rows(text, width, 0).map(move |row| row.styled(&mut style_at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indentation_is_removed_after_newlines_and_preserved_at_soft_wraps_and_checkpoints() {
        let text = "{\n    ab  cd\n    }";
        let index = RefCell::new(RowIndex {
            indent: 4,
            ..Default::default()
        });
        let lines: Vec<_> = visible_rows(&index, text, 2, 0)
            .map(|row| row.text)
            .collect();
        assert_eq!(lines, ["{", "ab", "  ", "cd", "}"]);

        let long = "x\n    y\n".repeat(80);
        let index = RefCell::new(RowIndex {
            indent: 4,
            ..Default::default()
        });
        assert_eq!(visible_rows(&index, &long, 2, 0).count(), 160);
        assert_eq!(
            visible_rows(&index, &long, 2, 129)
                .next()
                .map(|row| row.text),
            Some("y")
        );
    }

    #[test]
    fn seeks_by_row_or_byte_from_nearby_checkpoints_and_reflows_on_resize() {
        let text = "abc界def\n".repeat(500);
        let width = 4;
        let all: Vec<_> = rows(&text, width, 0).map(|row| row.start).collect();
        let index = RefCell::new(RowIndex::default());
        assert_eq!(
            indexed_rows(&index, &text, width, Position::Row(0)).count(),
            all.len()
        );
        for row in [1, 64, 111, 900] {
            for position in [Position::Row(row), Position::Byte(all[row])] {
                let (first, start) = index.borrow_mut().checkpoint(width, position);
                assert!(first <= row && row - first < ROW_INTERVAL);
                assert_eq!(start, all[first]);
                let (_, actual) = indexed_rows(&index, &text, width, position)
                    .nth(row - first)
                    .expect("target row");
                assert_eq!(actual.start, all[row]);
            }
        }
        assert_eq!(
            index.borrow_mut().checkpoint(14, Position::Row(400)),
            (0, 0)
        );
    }
}
