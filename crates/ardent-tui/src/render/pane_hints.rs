//! Show shortcuts in the last content lines of the focused pane.
use ardent_core::tags::TagSource;
use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Padding, Paragraph};

use crate::editor::PropertyList;
use crate::keymap::{Action::*, Context};
use crate::{Browser, Screen};

pub(super) fn draw(frame: &mut Frame<'_>, body: Rect, browser: &Browser) -> Rect {
    if !browser.show_key_hints
        || body.height < 2
        || body.width < 1
        || browser.dialog.as_ref().is_some_and(|d| !d.minimized)
    {
        return body;
    }
    let context = browser.context();
    let errors = matches!(browser.screen(), Some(Screen::Outline(page)) if page.errors.is_some());
    let property_hint = if errors { "inspect" } else { "property list" };
    let error_hint = if errors { "return" } else { "errors" };
    let groups: &[(&[_], &str)] = match (context, browser.screen()) {
        (Context::Outline, Some(Screen::Unavailable { .. })) => &[(&[PageUp, PageDown], "page")],
        (Context::Outline, Some(Screen::Outline(open))) if open.tag_input.is_some() => return body,
        (Context::Outline, _) if browser.open_path() == Some(crate::COMMAND_CATALOG) => &[
            (&[Next, Previous], "move"),
            (&[Fold, Unfold], "fold"),
            (&[ShowProperties], "properties"),
            (&[BrowseCommands], "return"),
        ],
        (Context::Outline, Some(Screen::Outline(open))) if open.document.is_tag_catalog() => &[
            (&[Next, Previous], "move"),
            (&[Fold, Unfold], "fold"),
            (&[ShowProperties], "properties"),
            (&[CreateChild], "new tag"),
            (&[Edit], "rename"),
            (&[Delete], "delete"),
            (&[BrowseTags], "return"),
        ],
        (Context::Outline, _) if errors => &[
            (&[Next, Previous], "move"),
            (&[Fold, Unfold], "fold"),
            (&[ShowProperties], property_hint),
            (&[BrowseErrors], error_hint),
        ],
        (Context::Outline, Some(Screen::Outline(open))) if open.create.is_none() => &[
            (&[BrowseErrors], error_hint),
            (&[BrowseTags], "browse tags"),
            (&[BrowseSettings], "settings"),
            (&[AssignTag], "assign tag"),
            (&[Next, Previous], "move"),
            (&[Fold, Unfold], "fold"),
            (&[ToggleProperties], "properties"),
            (&[ShowProperties], property_hint),
            (&[MinimizeNeighbor], "resize"),
            (&[Edit], "edit"),
            (&[ShowActions], "actions"),
            (&[RunCommand], "menu"),
            (&[AskAgent], "agent"),
            (&[ComposeAgent], "message bar"),
            (&[CreateChild], "child"),
            (&[Delete], "delete"),
            (&[MoveSiblingDown, MoveSiblingUp], "reorder"),
            (&[BrowseCommands], "commands"),
            (&[SemanticRename], "rename"),
        ],
        (Context::Source, _) => &[
            (&[Left, Next, Previous, Right], "move"),
            (&[ToggleProperties], "properties"),
            (&[ShowProperties], property_hint),
            (&[BrowseErrors], error_hint),
            (&[MinimizeNeighbor], "resize"),
            (&[HalfPageUp, HalfPageDown], "half page"),
            (&[PageUp, PageDown], "page"),
        ],
        (Context::Properties, _)
            if browser
                .property_cursor()
                .is_some_and(|c| c.list == PropertyList::Inline && c.inspections.is_empty()) =>
        {
            &[
                (&[Next, Previous], "move"),
                (&[Fold, Unfold], "fold"),
                (&[ShowProperties], "property"),
                (&[ShowTag], "tag"),
                (&[Edit], "edit"),
                (&[RunCommand], "menu"),
                (&[ComposeAgent], "message bar"),
                (&[AddProperty], "add property"),
                (&[AppendListItem], "append item"),
                (&[DeleteProperty], "delete property"),
            ]
        }
        _ => return body,
    };
    let hints = groups.iter().filter_map(|&(actions, label)| match actions {
        [Fold, Unfold] if context == Context::Properties && !matches!(browser.screen(), Some(Screen::Outline(open)) if open.inline_field_navigation(Unfold)) => None,
        [Edit] if context == Context::Properties && !matches!(browser.screen(), Some(Screen::Outline(open)) if open.cursor.as_ref().and_then(|cursor| open.row_target(cursor)).is_some()) => None,
        [AddProperty] if !matches!(browser.screen(), Some(Screen::Outline(open)) if open.cursor.as_ref().is_some_and(|cursor| open.can_add_property(cursor))) => None,
        [AppendListItem] if !matches!(browser.screen(), Some(Screen::Outline(open)) if open.cursor.as_ref().and_then(|cursor| open.list_for_append(cursor)).is_some()) => None,
        [DeleteProperty] if !matches!(browser.screen(), Some(Screen::Outline(open)) if open.cursor.as_ref().and_then(|cursor| open.inline_owned_property(cursor)).is_some()) => None,
        [RunCommand] if browser.is_single_file()
            || (context == Context::Outline && browser.actions.is_none())
            || (context == Context::Properties && browser.command_row().is_none()) => None,
        [BrowseCommands | SemanticRename] if browser.actions.is_none() => None,
        [ToggleProperties] if errors => None,
        [BrowseErrors] if !browser.can_browse_errors() => None,
        [BrowseSettings] if browser.open_settings.is_none() => None,
        [BrowseTags | AssignTag] if browser.tag_host.is_none() => None,
        [Edit | Delete] if matches!(browser.screen(), Some(Screen::Outline(open)) if open.document.is_tag_catalog() && open.catalog_tag().and_then(|id| open.document.tag_definitions.tag_source(id)) != Some(TagSource::Project)) => None,
        [Edit] if context == Context::Outline && !matches!(browser.screen(), Some(Screen::Outline(open)) if open.document.is_tag_catalog() || open.document.node_edit_action(open.tree.selected).is_some_and(|action| !action.is_empty())) => None,
        [ShowActions | CreateChild | Delete] | [MoveSiblingDown, MoveSiblingUp] if browser.actions.is_none() => None,
        [ComposeAgent] if !browser.can_open_bar() => None,
        [AskAgent] if browser.agent.is_none() => None,
        _ => browser.keymap.hint(context, actions, label),
    });
    let close: &[&str] = if errors {
        if browser
            .keymap
            .resolve(context, KeyCode::Enter.into())
            .is_none()
        {
            &["Enter inspect", "q/Esc close"]
        } else {
            &["q/Esc close"]
        }
    } else if context == Context::Properties
        || matches!(
            browser.open_path(),
            Some(crate::TAG_CATALOG | crate::COMMAND_CATALOG)
        )
    {
        &["q/Esc close"]
    } else if browser.is_single_file() {
        &["Esc close file", "q quit"]
    } else {
        &["q quit"]
    };
    footer(
        frame,
        body,
        hints.chain(close.iter().copied().map(String::from)),
        1,
    )
}

pub(super) fn footer(
    frame: &mut Frame<'_>,
    body: Rect,
    hints: impl IntoIterator<Item = String>,
    content_rows: u16,
) -> Rect {
    let inset = Block::default().padding(Padding::left(1)).inner(body);
    let list = aligned_footer(frame, inset, hints, content_rows);
    Rect {
        height: list.height,
        ..body
    }
}

pub(super) fn aligned_footer(
    frame: &mut Frame<'_>,
    body: Rect,
    hints: impl IntoIterator<Item = String>,
    content_rows: u16,
) -> Rect {
    if body.width == 0 {
        return body;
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
    let height = lines
        .len()
        .min(usize::from(body.height.saturating_sub(content_rows))) as u16;
    let [list, footer] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(height)]).areas(body);
    frame.render_widget(Paragraph::new(lines), footer);
    list
}
