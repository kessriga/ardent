//! Reserve the bottom of the terminal for feedback from the current operation.
use std::borrow::Cow;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::Block;

use super::{Paging, page, wrapped};
use crate::editor::PropertyList;
use crate::keymap::{Action, Context};
use crate::{Browser, Focus, Screen};

pub(super) fn draw(frame: &mut Frame<'_>, browser: &Browser) -> (Rect, Option<Paging>) {
    let screen = frame.area();
    if screen.height < 2 {
        return (screen, None);
    }
    let pending = browser.pending_action.as_ref().and_then(|op| op.status());
    let problem = problem(browser).filter(|_| pending.is_none());
    let editor = browser
        .property_cursor()
        .and_then(|cursor| cursor.draft.as_ref());
    let activity = pending.or_else(|| {
        editor.map(|draft| {
            if draft.saving() {
                "Saving…"
            } else {
                draft.mode_label().unwrap_or("Editing")
            }
        })
    });
    let notice = browser
        .list
        .update_notice
        .as_deref()
        .filter(|text| text.len() <= usize::from(screen.width) && screen.height >= 8);
    let startup = browser.startup.as_ref().map(|state| state.status());
    let text = problem
        .as_ref()
        .map(|(text, _, _)| text.as_ref())
        .or(activity)
        .or(startup.as_deref())
        .or(notice)
        .unwrap_or_default();
    let width = usize::from(screen.width);
    let limit = usize::from((screen.height / 3).max(1));
    let height = wrapped(text, width).take(limit).count().max(1) as u16;
    let [panes, bar] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(height)]).areas(screen);
    let style = Style::default()
        .bg(Color::DarkGray)
        .fg(if problem.is_some() {
            Color::LightRed
        } else {
            Color::White
        });
    frame.render_widget(Block::default().style(style), bar);
    let (scroll, pages_here) = problem
        .as_ref()
        .map_or((0, false), |(_, scroll, pages)| (*scroll, *pages));
    let paging = page(
        frame,
        bar,
        wrapped(text, width).skip(scroll).map(Line::from),
    );
    (panes, pages_here.then_some(paging))
}

fn problem(browser: &Browser) -> Option<(Cow<'_, str>, usize, bool)> {
    if let Some(Screen::Outline(open)) = browser.screen() {
        if let Some(draft) = &open.create
            && let Some(error) = &draft.error
        {
            return Some((
                error.into(),
                draft.error_scroll,
                browser.focus == Focus::Outline,
            ));
        }
        if let Some(cursor) = &open.cursor
            && cursor.list == PropertyList::Inline
            && cursor.inspections.is_empty()
            && let Some(error) = cursor.row_error()
        {
            return Some((
                error.into(),
                cursor.error_scroll,
                browser.focus != Focus::Explorer,
            ));
        }
    }
    if let Some(failure) = browser
        .open_path()
        .and_then(|path| browser.refresh_failures.get(path))
    {
        let keys = browser.keymap.keys(Context::Outline, Action::CreateChild);
        let text = format!(
            "Child created. Press {keys} in Outline to retry refresh.\n{}",
            failure.error
        );
        return Some((
            text.into(),
            failure.scroll,
            browser.focus == Focus::Outline && browser.property_cursor().is_none(),
        ));
    }
    browser
        .closed_draft_message
        .as_deref()
        .map(|text| (text.into(), 0, false))
}
