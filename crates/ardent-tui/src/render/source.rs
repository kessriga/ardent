//! Style the selected passage using offsets in the original source bytes.

mod cursor;
mod rows;

use std::borrow::Cow;

use ardent_core::highlight::{Category, Highlight};
use ardent_core::theme::Theme;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Line;

use super::{Paging, page};
use crate::Page;
pub(crate) use cursor::{Motion, ReadingCursor};
pub(super) use rows::{RowIndex, styled_rows, visible_rows};

impl Page {
    pub(crate) fn preview_indent(&self) -> usize {
        let node = &self.document.outline.nodes[self.tree.selected];
        let bytes = &self.document.bytes;
        let opening_indent = || {
            bytes
                .get(..node.range.start)
                .and_then(|before| before.rsplit(|&b| b == b'\n').next())
                .map_or(0, leading_indent)
        };
        match node.type_tag.as_str() {
            "rust.fn" => opening_indent(),
            "rust.body" => {
                let Some(block) = bytes
                    .get(node.range.clone())
                    .and_then(|b| b.strip_suffix(b"}"))
                else {
                    return 0;
                };
                let closing_line = block.rsplit(|&b| b == b'\n').next().unwrap_or_default();
                let indent = leading_indent(closing_line);
                if indent == closing_line.len() {
                    indent
                } else {
                    // A closing brace beside a statement uses the opening line's indentation.
                    opening_indent()
                }
            }
            _ => 0,
        }
    }

    pub(crate) fn reset_reading(&mut self) {
        self.scroll = 0;
        self.reading = ReadingCursor::with_indent(self.preview_indent());
    }
}

fn leading_indent(line: &[u8]) -> usize {
    line.iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count()
}

pub(crate) fn remember_top(open: &mut Page, width: usize) {
    let node = &open.document.outline.nodes[open.tree.selected];
    if let Some(bytes) = open.document.bytes.get(node.range.clone()) {
        open.reading
            .seek_row(&String::from_utf8_lossy(bytes), width, open.scroll);
    }
}

pub(crate) fn navigate(open: &mut Page, width: usize, height: usize, motion: Motion) {
    if height == 0 {
        return;
    }
    let node = &open.document.outline.nodes[open.tree.selected];
    if let Some(bytes) = open.document.bytes.get(node.range.clone()) {
        open.reading.step(
            &String::from_utf8_lossy(bytes),
            width,
            height,
            &mut open.scroll,
            motion,
        );
    }
}

pub(super) fn draw(
    frame: &mut Frame<'_>,
    area: Rect,
    open: &Page,
    theme: &Theme,
    focused: bool,
) -> Paging {
    let node = &open.document.outline.nodes[open.tree.selected];
    let Some(range) = node.source_range() else {
        return page(frame, area, std::iter::empty());
    };
    let Some(bytes) = open.document.bytes.get(range) else {
        return page(
            frame,
            area,
            std::iter::once(Line::from("Invalid source range")),
        );
    };
    let text = String::from_utf8_lossy(bytes);
    let spans = &open.document.highlights;
    let first = spans.partition_point(|span| span.range.end <= node.range.start);
    let lossy_bytes = if matches!(text, Cow::Owned(_)) {
        bytes
    } else {
        &[]
    };
    let mut style_at = source_style(lossy_bytes, node.range.start, &spans[first..], theme);
    let width = usize::from(area.width);
    let height = usize::from(area.height);
    let mut scroll = open.scroll;
    if height > 0
        && (focused || open.reading.has_position())
        && let Some((start, column, row)) = open.reading.view(&text, width, height, scroll)
    {
        scroll = start;
        if focused {
            frame.set_cursor_position((area.x + column as u16, area.y + row as u16));
        }
    }
    let mut paging = page(
        frame,
        area,
        open.reading
            .visible_rows(&text, width, scroll)
            .map(|row| row.styled(&mut style_at)),
    );
    paging.source_top = Some(scroll);
    paging
}

fn source_style<'a>(
    lossy_bytes: &'a [u8],
    start: usize,
    mut spans: &'a [Highlight],
    theme: &'a Theme,
) -> impl FnMut(usize) -> Style + 'a {
    // Each invalid UTF-8 sequence becomes a three-byte replacement character in the displayed string.
    let mut replacements = lossy_bytes
        .utf8_chunks()
        .scan(0, |decoded, chunk| {
            if chunk.invalid().is_empty() {
                return None;
            }
            *decoded += chunk.valid().len() + '�'.len_utf8();
            Some((*decoded, '�'.len_utf8() - chunk.invalid().len()))
        })
        .peekable();
    let mut extra = 0;
    move |decoded| {
        while let Some((_, growth)) = replacements.next_if(|(end, _)| *end <= decoded) {
            extra += growth;
        }
        let offset = start + (decoded - extra);
        if spans.first().is_some_and(|span| span.range.end <= offset) {
            spans = &spans[spans.partition_point(|span| span.range.end <= offset)..];
        }
        let Some(span) = spans.first().filter(|span| span.range.contains(&offset)) else {
            return Style::default();
        };
        if let Some(rgb) = theme.source.get(&span.category) {
            return Style::default().fg(super::rgb(rgb));
        }
        Style::default().fg(match span.category {
            Category::Keyword => Color::Magenta,
            Category::StringLiteral => Color::Green,
            Category::Comment => Color::Cyan,
            Category::Heading => Color::Yellow,
            Category::Code => Color::Green,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use ardent_core::highlight::{Category, Highlight};
    use ardent_core::outline::Outline;
    use ardent_core::theme::Theme;
    use ratatui::Terminal;
    use ratatui::backend::{Backend, TestBackend};
    use ratatui::style::Color;

    use super::{Motion, draw, navigate, remember_top};
    use crate::{Document, Page};

    fn page() -> io::Result<Page> {
        let bytes = b"0123456789".to_vec();
        Page::new(Document {
            outline: Outline::build("test", "a.txt", &bytes, &[]),
            highlights: [Highlight {
                range: 2..9,
                category: Category::Code,
            }]
            .into(),
            properties: Default::default(),
            hidden_empty_nodes: Default::default(),
            names: Default::default(),
            tags: Default::default(),
            declarations: Default::default(),
            tag_definitions: Default::default(),
            property_definitions: Default::default(),
            diagnostics: Vec::new(),
            edits: Default::default(),
            bytes,
        })
    }

    #[test]
    fn body_preview_aligns_braces_keeps_nested_indent_and_styles_original_bytes()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::keymap::Action;
        use crate::tests::scanned_document;
        use ardent_core::outline::ScannedNode;

        let text = "#[inline]\n\tfn f() {\r\n\t    call();\r\n\t\r\nraw\r\n\t}";
        let brace = text.find('{').expect("body");
        let call = text.find("call").expect("token");
        let function = ScannedNode {
            kind: "fn".into(),
            declared_name: false,
            label: "f".into(),
            range: 0..text.len(),
            label_ranges: vec![],
            children: vec![ScannedNode {
                kind: "body".into(),
                declared_name: true,
                label: "body".into(),
                range: brace..text.len(),
                label_ranges: vec![],
                children: vec![],
            }],
        };
        let mut document = scanned_document("rust", "f.rs", text.into(), &[function]);
        document.highlights = [Highlight {
            range: call..call + 4,
            category: Category::Keyword,
        }]
        .into();
        let mut open = Page::new(document)?;
        let mut terminal = Terminal::new(TestBackend::new(16, 6))?;
        terminal.draw(|frame| {
            draw(frame, frame.area(), &open, &Theme::default(), false);
        })?;
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(1, 5)].symbol(), "}");
        assert_eq!(buffer[(5, 2)].symbol(), "c");

        open.tree.navigate(Action::Next);
        open.tree.navigate(Action::Unfold);
        open.tree.navigate(Action::Next);
        open.reset_reading();
        terminal.draw(|frame| {
            draw(frame, frame.area(), &open, &Theme::default(), true);
        })?;
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 0)].symbol(), "{");
        assert_eq!(buffer[(0, 4)].symbol(), "}");
        assert_eq!(buffer[(4, 1)].symbol(), "c");
        assert_eq!(buffer[(4, 1)].fg, Color::Magenta);
        assert_eq!(buffer[(0, 3)].symbol(), "r");

        // Moving left at the closing brace must keep the cursor on that brace.
        navigate(&mut open, 16, 5, Motion::PageDown);
        navigate(&mut open, 16, 5, Motion::Left);
        terminal.draw(|frame| {
            draw(frame, frame.area(), &open, &Theme::default(), true);
        })?;
        let cursor = terminal.backend_mut().get_cursor_position()?;
        assert_eq!((cursor.x, cursor.y), (0, 4));
        Ok(())
    }

    #[test]
    fn function_preview_discounts_the_first_lines_indentation() -> io::Result<()> {
        use crate::keymap::Action;
        use crate::tests::scanned_document;
        use ardent_core::outline::ScannedNode;

        for (enclosing_indent, lines) in [
            (
                "        ",
                vec![
                    "pub fn entries() -> [u8; 1] {",
                    "    [",
                    "        1,",
                    "    ]",
                    "}",
                ],
            ),
            (
                "\t",
                vec!["#[inline]", "fn entry(", "    &self,", ") -> u8;"],
            ),
        ] {
            let text = lines
                .iter()
                .map(|line| format!("{enclosing_indent}{line}"))
                .collect::<Vec<_>>()
                .join("\n");
            let range = enclosing_indent.len()..text.len();
            let function = ScannedNode {
                kind: "fn".into(),
                declared_name: false,
                label: "entry".into(),
                range: range.clone(),
                label_ranges: vec![],
                children: vec![],
            };
            let mut page = Page::new(scanned_document(
                "rust",
                "entries.rs",
                text.clone(),
                &[function],
            ))?;
            assert_eq!(page.preview_indent(), 0);
            page.tree.navigate(Action::Next);
            page.reset_reading();
            let displayed = page
                .reading
                .visible_rows(&text[range], 80, 0)
                .map(|row| row.text)
                .collect::<Vec<_>>();
            assert_eq!(displayed, lines);
        }
        Ok(())
    }

    #[test]
    fn draws_the_same_character_after_paging_refresh_resize_and_focus_changes()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut previous = page()?;
        previous.scroll = 1;
        remember_top(&mut previous, 4);
        let mut open = page()?;
        open.restore(previous);
        let mut terminal = Terminal::new(TestBackend::new(3, 2))?;
        for focused in [true, false, true] {
            terminal.draw(|frame| {
                draw(frame, frame.area(), &open, &Theme::default(), focused);
            })?;
            assert_eq!(terminal.backend().cursor_visible(), focused);
            if focused {
                let pos = terminal.backend_mut().get_cursor_position()?;
                let cell = &terminal.backend().buffer()[pos];
                assert_eq!((cell.symbol(), cell.fg), ("4", Color::Green));
            }
        }
        navigate(&mut open, 3, 2, Motion::Down);
        terminal.draw(|frame| {
            draw(frame, frame.area(), &open, &Theme::default(), true);
        })?;
        let pos = terminal.backend_mut().get_cursor_position()?;
        assert_eq!(terminal.backend().buffer()[pos].symbol(), "7");
        terminal.backend_mut().resize(8, 2);
        let mut top = None;
        terminal.draw(|frame| {
            top = draw(frame, frame.area(), &open, &Theme::default(), false).source_top;
        })?;
        assert_eq!(top, Some(0));
        assert_eq!(open.document.bytes, b"0123456789");
        Ok(())
    }
}
