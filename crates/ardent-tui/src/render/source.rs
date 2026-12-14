//! Style the selected passage using offsets in the original source bytes.

mod cursor;
mod rows;

use std::borrow::Cow;

use ardent_core::highlight::{Category, Highlight};
use ardent_core::outline::Node;
use ardent_core::theme::Theme;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::{Paging, page};
use crate::body::BodyText;
use crate::{Document, Page};
pub(crate) use cursor::{Motion, ReadingCursor};
pub(crate) use rows::RowIndex;
pub(super) use rows::{indexed_page, styled_rows, visible_rows};

impl Document {
    /// The body shown in the source pane and the body editor, including when edits are disabled.
    pub(crate) fn body_text(&self, index: usize) -> Option<BodyText> {
        body_text(self.outline.nodes.get(index)?, &self.bytes)
    }
}

fn body_text(node: &Node, bytes: &[u8]) -> Option<BodyText> {
    if node.type_tag != "rust.body" {
        return None;
    }
    rust_body(node, bytes)
}

fn rust_body(node: &Node, bytes: &[u8]) -> Option<BodyText> {
    if node.range.len() < 2 {
        return None;
    }
    BodyText::from_source(bytes, node.range.start + 1..node.range.end - 1)
}

/// Supply the surrounding Rust layout for bare proposed code. Explicit body interiors keep their bytes.
pub fn format_agent_body(node: &Node, source: &[u8], value: &str) -> Option<String> {
    let spacing = [' ', '\t', '\r', '\n'];
    if value.is_empty() || (value.starts_with(spacing) && value.ends_with(spacing)) {
        return None;
    }
    Some(rust_body(node, source)?.format_agent_code(value))
}

/// The unwrapped passage displayed in Source, with the surrounding source indentation removed.
pub fn source_content<'a>(node: &Node, bytes: &'a [u8]) -> Option<Cow<'a, str>> {
    let range = node.source_range()?;
    let passage = bytes.get(range.clone())?;
    if let Some(body) = body_text(node, bytes) {
        return Some(Cow::Owned(body.text().to_owned()));
    }
    let text = String::from_utf8_lossy(passage);
    if !text.contains('\n') {
        return Some(text);
    }
    let indent = passage_indent(bytes, range.start, passage);
    if indent == 0 {
        return Some(text);
    }
    let mut lines = text.split_inclusive('\n');
    let mut content = String::from(lines.next().unwrap_or_default());
    for line in lines {
        content.push_str(&line[leading_indent(line.as_bytes()).min(indent)..]);
    }
    Some(Cow::Owned(content))
}

fn passage_indent(bytes: &[u8], start: usize, passage: &[u8]) -> usize {
    if passage.is_empty() || passage.len() == bytes.len() {
        return 0;
    }
    closing_indent(passage).unwrap_or_else(|| {
        let before = &bytes[..start];
        leading_indent(before.rsplit(|&b| b == b'\n').next().unwrap_or_default())
    })
}

impl Page {
    pub(crate) fn preview_indent(&self) -> usize {
        let node = &self.document.outline.nodes[self.tree.selected];
        if self.body_preview.is_some() {
            return 0;
        }
        node.source_range()
            .and_then(|range| {
                self.document
                    .bytes
                    .get(range.clone())
                    .map(|p| passage_indent(&self.document.bytes, range.start, p))
            })
            .unwrap_or_default()
    }

    pub(crate) fn restore_reading(&mut self, previous: &mut Self) {
        self.reset_reading();
        let node = &self.document.outline.nodes[self.tree.selected];
        let old = &previous.document.outline.nodes[previous.tree.selected];
        if node.path != old.path || self.preview_indent() != previous.preview_indent() {
            return;
        }
        // A node can move in the file while its displayed passage and cursor position stay the same.
        let same_text = match (&self.body_preview, &previous.body_preview) {
            (Some(now), Some(old)) => now.text() == old.text(),
            (None, None) => self
                .document
                .bytes
                .get(node.range.clone())
                .is_some_and(|text| Some(text) == previous.document.bytes.get(old.range.clone())),
            _ => false,
        };
        if same_text {
            self.scroll = previous.scroll;
            self.reading = std::mem::take(&mut previous.reading);
        }
    }

    pub(crate) fn reset_reading(&mut self) {
        self.scroll = 0;
        self.body_preview = self.document.body_text(self.tree.selected);
        self.reading = ReadingCursor::with_indent(self.preview_indent());
    }
}

// A group can open on a deeper continuation line than its contents. Its standalone closer gives the base.
fn closing_indent(passage: &[u8]) -> Option<usize> {
    let closer = match passage.first()? {
        b'{' => b'}',
        b'[' => b']',
        b'(' => b')',
        _ => return None,
    };
    let before_closer = passage.trim_ascii_end().strip_suffix(&[closer])?;
    let newline = before_closer.iter().rposition(|&b| b == b'\n')?;
    let closing_line = &before_closer[newline + 1..];
    let indent = leading_indent(closing_line);
    (indent == closing_line.len()).then_some(indent)
}

fn leading_indent(line: &[u8]) -> usize {
    line.iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count()
}

fn passage_text<'a>(bytes: &'a [u8], body: Option<&'a BodyText>) -> Cow<'a, str> {
    match body {
        Some(body) => Cow::Borrowed(body.text()),
        None => String::from_utf8_lossy(bytes),
    }
}

pub(crate) fn remember_top(open: &mut Page, width: usize) {
    let node = &open.document.outline.nodes[open.tree.selected];
    if let Some(bytes) = open.document.bytes.get(node.range.clone()) {
        let text = passage_text(bytes, open.body_preview.as_ref());
        open.reading.seek_row(&text, width, open.scroll);
    }
}

pub(crate) fn navigate(open: &mut Page, width: usize, height: usize, motion: Motion) {
    if height == 0 {
        return;
    }
    let node = &open.document.outline.nodes[open.tree.selected];
    if let Some(bytes) = open.document.bytes.get(node.range.clone()) {
        let text = passage_text(bytes, open.body_preview.as_ref());
        open.reading
            .step(&text, width, height, &mut open.scroll, motion);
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
        return Paging::default();
    };
    let body = open.body_preview.as_ref();
    let text = passage_text(bytes, body);
    let spans = &open.document.highlights;
    let first = spans.partition_point(|span| span.range.end <= node.range.start);
    let lossy_bytes = if matches!(text, Cow::Owned(_)) {
        bytes
    } else {
        &[]
    };
    let mut style_at = source_style(lossy_bytes, node.range.start, body, &spans[first..], theme);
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
    paging.first_row = Some(scroll);
    paging
}

fn source_style<'a>(
    lossy_bytes: &'a [u8],
    start: usize,
    body: Option<&'a BodyText>,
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
        let offset = match body {
            Some(body) => match body.source_offset(decoded) {
                Some(offset) => offset,
                None => return Style::default(),
            },
            None => start + (decoded - extra),
        };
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
            action_revision: String::new(),
            outline: Outline::build("test", "a.txt", &bytes, &[]),
            highlights: [Highlight {
                range: 2..9,
                category: Category::Code,
            }]
            .into(),
            properties: Default::default(),
            hidden_empty_nodes: Default::default(),
            names: Default::default(),
            tag_entries: Default::default(),
            local_members: Default::default(),
            tags: Default::default(),
            declarations: Default::default(),
            tag_definitions: Default::default(),
            view_declarations: Default::default(),
            expressions: Default::default(),
            empty_strings: Default::default(),
            property_definitions: Default::default(),
            value_types: Default::default(),
            reference_choices: Default::default(),
            tag_choices: None,
            property_catalog: None,
            property_uses: Default::default(),
            source_unsets: Default::default(),
            orphaned_references: Default::default(),
            diagnostics: Vec::new(),
            edits: Default::default(),
            bytes,
        })
    }

    #[test]
    fn body_preview_hides_braces_and_maps_highlighting_and_motion_through_indented_crlf_lines()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::keymap::Action;
        use crate::tests::scanned_document;
        use ardent_core::outline::ScannedNode;

        let text =
            "#[inline]\n\tfn f() {\r\n\t    call();\r\n\t        café();\r\n\t    done();\r\n\t}";
        let load = |text: &str| {
            let brace = text.find('{').expect("body");
            let call = text.find("call").expect("token");
            let cafe = text.find("café").expect("token");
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
            document.highlights = [
                Highlight {
                    range: call..call + 4,
                    category: Category::Keyword,
                },
                Highlight {
                    range: cafe..cafe + "café".len(),
                    category: Category::Code,
                },
            ]
            .into();
            Page::new(document)
        };
        let mut open = load(text)?;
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
        assert_eq!(
            (buffer[(0, 0)].symbol(), buffer[(0, 0)].fg),
            ("c", Color::Magenta)
        );
        assert_eq!(buffer[(4, 1)].symbol(), "c");
        assert_eq!(
            (buffer[(7, 1)].symbol(), buffer[(7, 1)].fg),
            ("é", Color::Green)
        );
        assert_eq!(buffer[(0, 2)].symbol(), "d");
        assert_eq!(buffer[(0, 3)].symbol(), " ");

        terminal.backend_mut().resize(16, 2);
        navigate(&mut open, 16, 2, Motion::PageDown);
        navigate(&mut open, 16, 2, Motion::Left);
        terminal.draw(|frame| {
            draw(frame, frame.area(), &open, &Theme::default(), true);
        })?;
        let cursor = terminal.backend_mut().get_cursor_position()?;
        assert_eq!((cursor.x, cursor.y), (0, 1));
        assert_eq!(terminal.backend().buffer()[cursor].symbol(), "d");
        remember_top(&mut open, 16);
        navigate(&mut open, 16, 2, Motion::Right);
        terminal.draw(|frame| {
            draw(frame, frame.area(), &open, &Theme::default(), true);
        })?;
        let cursor = terminal.backend_mut().get_cursor_position()?;
        assert_eq!((cursor.x, cursor.y), (1, 0));
        assert_eq!(terminal.backend().buffer()[(4, 0)].fg, Color::Green);

        let mut refreshed = load(&format!("// moved function\n{text}"))?;
        refreshed.restore(open);
        terminal.draw(|frame| {
            draw(frame, frame.area(), &refreshed, &Theme::default(), true);
        })?;
        let cursor = terminal.backend_mut().get_cursor_position()?;
        assert_eq!((cursor.x, cursor.y), (1, 0));
        assert_eq!(terminal.backend().buffer()[(7, 0)].fg, Color::Green);
        Ok(())
    }

    #[test]
    fn source_previews_use_the_range_independently_of_the_plugin() -> io::Result<()> {
        use crate::keymap::Action;
        use crate::tests::scanned_document;
        use ardent_core::outline::ScannedNode;

        for (format, kind, before, indent, lines) in [
            (
                "rust",
                "struct",
                "    ",
                "    ",
                &[
                    "/// Gauge",
                    "#[derive(Debug)]",
                    "pub struct Gauge {",
                    "    offset: i16,",
                    "}",
                ][..],
            ),
            (
                "rust",
                "fn",
                "        ",
                "        ",
                &["pub fn entries() {", "    log();", "}"],
            ),
            (
                "rust",
                "fn",
                "\t",
                "\t",
                &["#[inline]", "fn entry(", "    &self,", ") -> u8;"],
            ),
            (
                "markdown",
                "item",
                "  ",
                "  ",
                &["- nested bullet", "  continuation"],
            ),
            // Part of the first line's indentation is inside the range.
            ("sample", "indented", "  ", "  ", &["  first", "    second"]),
            // Code preceding an inline selection adds no indentation of its own.
            (
                "sample",
                "inline",
                "    let café = ",
                "    ",
                &["first", "    second"],
            ),
            // This group opens on a continuation line indented more deeply than its closing bracket.
            (
                "sample",
                "group",
                "\n        call",
                "    ",
                &["[", "    value,", "]"],
            ),
        ] {
            let text = format!("{before}{}", lines.join(&format!("\n{indent}")));
            let range = before.len()..text.len();
            let entry = ScannedNode {
                kind: kind.into(),
                declared_name: false,
                label: "selection".into(),
                range: range.clone(),
                label_ranges: vec![],
                children: vec![],
            };
            let mut page = Page::new(scanned_document(format, "example", text.clone(), &[entry]))?;
            assert_eq!(page.preview_indent(), 0);
            page.tree.navigate(Action::Next);
            page.reset_reading();
            let displayed = page
                .reading
                .visible_rows(&text[range], 80, 0)
                .map(|row| row.text)
                .collect::<Vec<_>>();
            assert_eq!(displayed, lines, "{format}.{kind}");
            assert_eq!(
                super::source_content(&page.document.outline.nodes[1], text.as_bytes()).as_deref(),
                Some(lines.join("\n").as_str())
            );
        }
        Ok(())
    }

    #[test]
    fn closing_indent_requires_a_matching_delimiter_on_its_own_line() {
        for (passage, expected) in [
            ("(\r\n    value\r\n  )\r\n", Some(2)),
            ("{\n  }", Some(2)),
            ("[\n  }", None),
            ("(\n  value)", None),
            ("[]", None),
        ] {
            assert_eq!(
                super::closing_indent(passage.as_bytes()),
                expected,
                "{passage:?}"
            );
        }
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
            top = draw(frame, frame.area(), &open, &Theme::default(), false).first_row;
        })?;
        assert_eq!(top, Some(0));
        assert_eq!(open.document.bytes, b"0123456789");
        Ok(())
    }
}
