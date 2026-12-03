//! Keyboard hints for property navigation and value editing.
use ratatui::Frame;
use ratatui::layout::Rect;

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
        let status = draft.edit_status(body.width.saturating_sub(1).into());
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
    super::super::pane_hints::footer(frame, body, hints, 3)
}
