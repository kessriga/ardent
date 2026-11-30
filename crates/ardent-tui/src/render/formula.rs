//! Draw a node's CEL expression above the browser panes.
use std::borrow::Cow;
use std::collections::VecDeque;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Paragraph};

use super::{Paging, page, printable, styled_rows, wrapped};
use crate::editor::{Draft, PropertyCursor};

pub(super) fn draw(
    frame: &mut Frame<'_>,
    draft: &Draft,
    name: &str,
    cursor: &PropertyCursor,
) -> Paging {
    let screen = frame.area();
    let width = screen.width.saturating_sub((screen.width / 8).min(16));
    let height = screen.height.saturating_sub(screen.height / 4);
    let area = Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, area);
    let body = if area.height >= 3 && area.width >= 3 {
        let block = Block::bordered()
            .border_style(Style::default().fg(Color::Cyan))
            .title(format!(" CEL · {} ", printable(name)))
            .title_bottom(" Enter save · Alt+Enter newline · Esc cancel ");
        let inner = block.inner(area);
        frame.render_widget(block, area);
        inner
    } else {
        area
    };

    let error_height = cursor.error.as_ref().map_or(0, |error| {
        wrapped(error, body.width.into())
            .take(usize::from(body.height / 2))
            .count() as u16
    });
    let [editor, errors] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(error_height)]).areas(body);
    frame.render_widget(Paragraph::new(visible_lines(draft, editor)), editor);
    if let Some(error) = &cursor.error {
        return page(
            frame,
            errors,
            wrapped(error, errors.width.into())
                .skip(cursor.error_scroll)
                .map(|line| Line::styled(line, Color::Red)),
        );
    }
    Paging::default()
}

fn visible_lines(draft: &Draft, area: Rect) -> Vec<Line<'static>> {
    if area.is_empty() {
        return Vec::new();
    }
    let mut text = Cow::Borrowed(draft.text.as_str());
    // End of line has no glyph for the caret to highlight.
    if text[draft.caret..].is_empty() || text[draft.caret..].starts_with(['\n', '\r']) {
        text.to_mut().insert(draft.caret, ' ');
    }
    let caret = Style::default().add_modifier(Modifier::REVERSED);
    let mut found = false;
    let mut lines = VecDeque::with_capacity(area.height.into());
    for line in styled_rows(&text, area.width.into(), |offset| {
        if offset == draft.caret {
            caret
        } else {
            Style::default()
        }
    }) {
        found |= line.spans.iter().any(|span| span.style == caret);
        if lines.len() == usize::from(area.height) {
            lines.pop_front();
        }
        lines.push_back(line);
        if found && lines.len() == usize::from(area.height) {
            break;
        }
    }
    Vec::from(lines)
}

#[cfg(test)]
mod tests {
    use std::io;

    use ardent_core::properties::EditKind;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::render::{draw, snapshot};
    use crate::tests::{editing_document, files};
    use crate::{Browser, Focus};

    #[test]
    fn formula_draft_wraps_and_keeps_focus_until_saved_or_cancelled()
    -> Result<(), Box<dyn std::error::Error>> {
        use KeyCode::{BackTab, Char, Down, End, Enter, Esc, Home, Left};
        let expression = format!("{}last", "x + ".repeat(80));
        let load = |_: &str| {
            let mut doc = editing_document("0")?;
            let target = doc.edits.get_mut(&(1, 2)).expect("writable row");
            target.kind = EditKind::Formula;
            target.row_name = "count".into();
            target.original = expression.clone();
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Char('e'), Down, Char('e'), BackTab] {
            browser.key(key, 4, false, &load);
        }
        assert_eq!(browser.focus, Focus::Outline);
        for width in [45, 90] {
            let (screen, _) = snapshot(&browser, width, 10);
            assert!(screen.iter().any(|s| s.contains("CEL · count")));
            assert!(screen.iter().any(|s| s.contains("last")));
            let mut terminal = Terminal::new(TestBackend::new(width, 10))?;
            terminal.draw(|frame| {
                draw(frame, &browser);
            })?;
            assert!(
                terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .any(|cell| cell.modifier.contains(Modifier::REVERSED))
            );
        }
        browser.handle_key(
            KeyEvent::new(Enter, KeyModifiers::ALT),
            &Paging::default(),
            &load,
            |_, _, _| Err(io::Error::other("unexpected save")),
        );
        for key in [Char('7'), Home, End, Left] {
            browser.key(key, 4, false, &load);
        }
        let mut submitted = String::new();
        browser.handle_key(
            KeyEvent::from(Enter),
            &Paging::default(),
            &load,
            |_, text, _| {
                submitted = text.to_owned();
                Err(io::Error::other("invalid expression"))
            },
        );
        assert_eq!(submitted, format!("{expression}\n7"));
        let (screen, _) = snapshot(&browser, 90, 18);
        assert!(
            screen
                .iter()
                .any(|line| line.contains("invalid expression"))
        );
        browser.key(Esc, 4, false, &load);
        let (screen, _) = snapshot(&browser, 90, 18);
        assert!(screen.iter().all(|line| !line.contains("CEL · count")));
        assert_eq!(browser.property_cursor().expect("selected property").row, 1);
        Ok(())
    }
}
