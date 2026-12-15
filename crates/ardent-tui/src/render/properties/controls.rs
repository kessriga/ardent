//! Keyboard hints for property navigation and value editing.
use ratatui::Frame;
use ratatui::layout::Rect;

use crate::editor::PropertyCursor;
use crate::inspector::ListControls;
use crate::keymap::{Action, Keymap};

pub(super) struct RowActions {
    pub list: ListControls,
    pub can_add_property: bool,
    pub can_delete_property: bool,
    pub can_edit: bool,
    pub can_run_command: bool,
    pub can_view_text: bool,
}

pub(super) fn draw(
    frame: &mut Frame<'_>,
    body: Rect,
    cursor: &PropertyCursor,
    keymap: &Keymap,
    row: RowActions,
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
    } else if cursor.error.is_some() {
        vec!["q/Esc close".into()]
    } else {
        let mut actions = vec![
            (Action::ShowProperties, "property"),
            (Action::ShowTag, "tag"),
            (Action::ToggleGroup, "group"),
            (Action::ToggleGroups, "all groups"),
        ];
        if row.can_view_text {
            actions.insert(0, (Action::ViewText, "view"));
        }
        if row.can_run_command {
            actions.push((Action::RunCommand, "menu"));
            actions.push((Action::ComposeAgent, "message bar"));
        }
        if row.can_add_property {
            actions.push((Action::AddProperty, "add property"));
        }
        if row.list.can_append {
            actions.push((Action::AppendListItem, "append item"));
        }
        if row.list.can_edit_item {
            actions.push((Action::Edit, "edit item"));
            actions.push((Action::DeleteProperty, "delete item"));
        }
        if row.can_delete_property {
            actions.push((Action::DeleteProperty, "delete property"));
        }
        if row.can_edit {
            actions.push((Action::Edit, "edit"));
        }
        keymap.list_hints(&actions)
    };
    super::super::pane_hints::footer(frame, body, hints, 3)
}
