//! Keyboard hints for property navigation and value editing.
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::editor::PropertyCursor;
use crate::inspector::Row;
use crate::keymap::{Action, Context, Keymap};

pub(super) fn draw(
    frame: &mut Frame<'_>,
    body: Rect,
    cursor: &PropertyCursor,
    keymap: &Keymap,
    selected: Option<(&Row<'_>, bool)>,
) -> Rect {
    if body.height <= 3 || body.width == 0 {
        return body;
    }
    let mut hints = Vec::new();
    if let Some(draft) = cursor.draft.as_ref() {
        let status = draft.edit_status(body.width.into());
        if !status.is_empty() {
            hints.push(status);
        }
    } else {
        let mut hint = |action, label| {
            let keys = keymap.keys(Context::Properties, action);
            if !keys.is_empty() {
                hints.push(format!("{keys} {label}"));
            }
        };
        if cursor.row_error().is_none() {
            hint(Action::Previous, "up");
            hint(Action::Next, "down");
            hint(Action::Fold, "fold");
            hint(Action::Unfold, "unfold");
            if let Some((row, writable)) = selected {
                if row.declaration.is_some() {
                    hint(Action::ShowProperties, "property");
                }
                if row.tag_value().is_some() {
                    hint(Action::ShowTag, "tag");
                }
                if writable {
                    hint(Action::Edit, "edit");
                }
            }
        }
        if !cursor.inspections.is_empty() {
            hints.push("Esc back".into());
            hints.push("q close".into());
        } else {
            hints.push("q/Esc close".into());
        }
    }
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
