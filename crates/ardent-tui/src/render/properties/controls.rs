//! Keyboard hints for property navigation and value editing.
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::editor::PropertyCursor;
use crate::keymap::{Action, Keymap};

pub(super) fn draw(
    frame: &mut Frame<'_>,
    body: Rect,
    cursor: &PropertyCursor,
    keymap: &Keymap,
) -> Rect {
    if body.height <= 3 || body.width == 0 {
        return body;
    }
    let hints = if let Some(draft) = cursor.draft.as_ref() {
        let status = draft.edit_status(body.width.into());
        if status.is_empty() {
            return body;
        }
        vec![status]
    } else if cursor.row_error().is_some() {
        vec!["q/Esc close".into()]
    } else {
        keymap.list_hints(&[
            (Action::ShowProperties, "property"),
            (Action::ShowTag, "tag"),
        ])
    };
    let mut lines: Vec<Line<'_>> = Vec::new();
    for hint in hints {
        let hint = Span::raw(hint);
        if let Some(last) = lines.last_mut()
            && last.width() + 3 + hint.width() <= usize::from(body.width)
        {
            last.push_span(" · ");
            last.push_span(hint);
        } else {
            lines.push(Line::from(hint));
        }
    }
    let height = lines.len().min(usize::from(body.height.saturating_sub(3))) as u16;
    let [list, footer] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(height)]).areas(body);
    frame.render_widget(Paragraph::new(lines), footer);
    list
}
