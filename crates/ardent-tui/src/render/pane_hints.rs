//! Show shortcuts on the focused document pane's bottom border.
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;

use crate::editor::PropertyList;
use crate::keymap::{Action::*, Context};
use crate::{Browser, Screen};

pub(super) fn draw(frame: &mut Frame<'_>, pane: Rect, browser: &Browser) {
    if pane.height < 3 || pane.width < 4 || browser.dialog.as_ref().is_some_and(|d| !d.minimized) {
        return;
    }
    let context = browser.context();
    let groups: &[(&[_], &str)] = match (context, browser.screen()) {
        (Context::Outline, Some(Screen::Unavailable { .. })) => &[(&[PageUp, PageDown], "page")],
        (Context::Outline, Some(Screen::Outline(open))) if open.create.is_none() => &[
            (&[Next, Previous], "move"),
            (&[Fold, Unfold], "fold"),
            (&[ShowProperties], "properties"),
            (&[ShowActions], "actions"),
            (&[AskAgent], "agent"),
            (&[CreateChild], "child"),
            (&[ToggleProperties], "inline"),
        ],
        (Context::Source, _) => &[
            (&[Left, Next, Previous, Right], "move"),
            (&[HalfPageUp, HalfPageDown], "half page"),
            (&[PageUp, PageDown], "page"),
            (&[MinimizeNeighbor], "resize"),
        ],
        (Context::Properties, _)
            if browser
                .property_cursor()
                .is_some_and(|c| c.list == PropertyList::Inline && c.inspections.is_empty()) =>
        {
            &[
                (&[Next, Previous], "move"),
                (&[ShowProperties], "property"),
                (&[ShowTag], "tag"),
                (&[Edit], "edit"),
            ]
        }
        _ => return,
    };
    let hints = groups.iter().filter_map(|&(actions, label)| match actions {
        [ShowActions | CreateChild] if browser.actions.is_none() => None,
        [AskAgent] if browser.agent.is_none() => None,
        _ => browser.keymap.hint(context, actions, label),
    });
    let close = if context == Context::Properties {
        "q/Esc close"
    } else {
        "q quit"
    };
    let mut line = Line::default();
    for hint in hints.chain(std::iter::once(close.into())) {
        let separator = if line.spans.is_empty() { " " } else { " · " };
        if line.width() + separator.chars().count() + Line::from(hint.as_str()).width() + 1
            > usize::from(pane.width - 2)
        {
            break;
        }
        line.push_span(separator);
        line.push_span(hint);
    }
    if !line.spans.is_empty() {
        line.push_span(" ");
        frame.render_widget(
            line,
            Rect::new(pane.x + 1, pane.bottom() - 1, pane.width - 2, 1),
        );
    }
}
