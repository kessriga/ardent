//! Single-line summaries and word-wrapped reading pages for descriptions.

use ratatui::text::Line;
use unicode_segmentation::UnicodeSegmentation;

use super::{Paging, prefix, printable};

pub(crate) fn description_preview(label: &str, description: &str, width: usize) -> String {
    let line = description.lines().next().unwrap_or_default();
    let mut preview = format!("{label}: ");
    let label_width = Line::from(preview.as_str()).width();
    if label_width > width || (label_width == width && !description.is_empty()) {
        if width == 0 {
            return String::new();
        }
        return format!("{}…", prefix(&preview, width - 1).trim_end());
    }
    let available = width - label_width;
    if line.len() == description.len() && prefix(line, available) == line {
        preview.push_str(&printable(line));
        return preview;
    }
    let head = prefix(line, available.saturating_sub(1));
    let end = if line[head.len()..].starts_with(char::is_whitespace) || head == line {
        head.len()
    } else {
        head.rfind(char::is_whitespace).unwrap_or(0)
    };
    preview.push_str(&printable(head[..end].trim_end()));
    preview.push('…');
    preview
}

fn wrapped_line(mut rest: &str, width: usize) -> impl Iterator<Item = (usize, String)> + '_ {
    let len = rest.len();
    let mut blank = rest.is_empty();
    std::iter::from_fn(move || {
        let start = len - rest.len();
        if width == 0 || rest.is_empty() {
            return std::mem::take(&mut blank).then(|| (start, String::new()));
        }
        let head = prefix(rest, width);
        if head.is_empty() {
            // A wide grapheme cannot fit in a one-cell pane.
            rest = &rest[rest.graphemes(true).next()?.len()..];
            return Some((start, "�".into()));
        }
        let end = if head.len() == rest.len() || rest[head.len()..].starts_with(char::is_whitespace)
        {
            head.len()
        } else {
            head.rfind(char::is_whitespace)
                .filter(|&i| !head[..i].trim().is_empty())
                .unwrap_or(head.len())
        };
        let row = printable(rest[..end].trim_end());
        rest = rest[end..].trim_start();
        Some((start, row))
    })
}

pub(super) fn styled_description_lines(
    text: &str,
    width: usize,
    height: usize,
    style: &super::property_style::PropertyStyle,
) -> Vec<Line<'static>> {
    let mut last_byte = 0;
    let mut printable_byte = 0;
    description_rows(text, width)
        .take(height)
        .map(|(byte, row)| {
            printable_byte += super::property_style::printable_len(&text[last_byte..byte]);
            last_byte = byte;
            // A replacement for a wide glyph in a one-cell pane can differ in UTF-8 length.
            if row == "�" {
                Line::styled(row, style.at(printable_byte))
            } else {
                style.line(row, printable_byte)
            }
        })
        .collect()
}

fn description_rows(text: &str, width: usize) -> impl Iterator<Item = (usize, String)> + '_ {
    let mut start = 0;
    text.split('\n').flat_map(move |line| {
        let offset = start;
        start += line.len() + 1;
        wrapped_line(line.trim_end_matches('\r'), width)
            .map(move |(column, row)| (offset + column, row))
    })
}

pub(crate) fn description_page(
    text: &str,
    width: usize,
    height: usize,
    scroll: usize,
) -> (Vec<Line<'static>>, Paging) {
    let rows = || description_rows(text, width);
    let mut start = scroll;
    let mut visible = rows().skip(start).peekable();
    if start > 0 && visible.peek().is_none() {
        start = rows().count().saturating_sub(height);
        visible = rows().skip(start).peekable();
    }
    let lines = visible
        .by_ref()
        .take(height)
        .map(|(_, row)| Line::from(row))
        .collect();
    (
        lines,
        Paging {
            width,
            page_height: height,
            first_row: Some(start),
            more: visible.next().is_some(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::CellWidth;

    #[test]
    fn previews_fit_terminal_cells_and_stop_at_whole_words() {
        let label = "⚬ 説明";
        let text = "one 界界 three";
        for width in 0..30 {
            let line = description_preview(label, text, width);
            assert!(
                usize::from(line.as_str().cell_width()) <= width,
                "{width}: {line}"
            );
        }
        assert_eq!(description_preview(label, text, 15), "⚬ 説明: one…");
        assert_eq!(description_preview(label, "one\ntwo", 30), "⚬ 説明: one…");
        assert_eq!(
            description_preview(label, text, 30),
            "⚬ 説明: one 界界 three"
        );
    }
}
