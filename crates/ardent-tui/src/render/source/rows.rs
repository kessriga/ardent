//! Wrap and measure the same graphemes that Ratatui draws.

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
pub(super) struct Row<'a> {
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

    pub(super) fn styled(self, style_at: &mut impl FnMut(usize) -> Style) -> Line<'static> {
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

pub(super) fn rows(text: &str, width: usize) -> impl Iterator<Item = Row<'_>> {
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

pub(in crate::render) fn styled_rows<'a>(
    text: &'a str,
    width: usize,
    mut style_at: impl FnMut(usize) -> Style + 'a,
) -> impl Iterator<Item = Line<'static>> + 'a {
    rows(text, width).map(move |row| row.styled(&mut style_at))
}
