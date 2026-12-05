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
                draft
                    .preview_status()
                    .or_else(|| draft.mode_label())
                    .unwrap_or("Editing")
            }
        })
    });
    let notice = browser
        .list
        .update_notice
        .as_deref()
        .filter(|text| text.len() <= usize::from(screen.width) && screen.height >= 8);
    let startup = browser.startup.as_ref().map(|state| state.status());
    let create_help = match browser.screen() {
        Some(Screen::Outline(page)) => page
            .create
            .as_deref()
            .and_then(|draft| draft.argument_help()),
        _ => None,
    };
    let ready = browser
        .dialog
        .iter()
        .chain(&browser.background_dialog)
        .find_map(|dialog| dialog.ready_command())
        .map(|command| {
            let keys = browser.keymap.keys(Context::Outline, command);
            format!("Agent request ready. Press {keys} in the outline to review.")
        });
    let text = problem
        .as_ref()
        .map(|(text, _, _)| text.as_ref())
        .or(activity)
        .or(create_help.as_deref())
        .or_else(|| browser.confirmation.as_ref().map(|(text, _)| text.as_str()))
        .or(ready.as_deref())
        .or(startup.as_deref())
        .or(notice)
        .unwrap_or_default();
    let mode = editor
        .and_then(|draft| draft.mode_label())
        .filter(|mode| problem.is_some() && usize::from(screen.width) > mode.len() + 1);
    let mode_width = mode.map_or(0, |mode| mode.len() as u16 + 1);
    let width = usize::from(screen.width - mode_width);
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
    let mut message = bar;
    message.width -= mode_width;
    if let Some(mode) = mode {
        let label = Rect::new(message.right() + 1, bar.y, mode_width - 1, 1);
        frame.render_widget(Line::styled(mode, Color::White), label);
    }
    let (scroll, pages_here) = problem
        .as_ref()
        .map_or((0, false), |(_, scroll, pages)| (*scroll, *pages));
    let paging = page(
        frame,
        message,
        wrapped(text, width).skip(scroll).map(Line::from),
    );
    (panes, pages_here.then_some(paging))
}

fn problem(browser: &Browser) -> Option<(Cow<'_, str>, usize, bool)> {
    if matches!(browser.screen(), Some(Screen::Unavailable { .. }))
        && let Some(cursor) = browser.property_cursor()
        && let Some(error) = cursor.row_error()
    {
        return Some((error.into(), cursor.error_scroll, true));
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::snapshot;
    use crate::tests::{editing_document, files};
    use crossterm::event::KeyCode::{Char, Down, Enter, PageDown, Tab};
    use std::io;

    #[test]
    fn rejected_inline_value_shows_the_vim_mode_while_paging_its_error() {
        let load = |_: &str| editing_document("invalid");
        let mut browser = Browser::new(files(None));
        browser.property_editor = crate::PropertyEditor::Vim;
        browser.enter(&load);
        for key in [Down, Tab, Down, Char('e')] {
            browser.key(key, 1, false, &load);
        }
        browser.handle_key(Enter.into(), &Paging::default(), &load, |_, _, _| {
            Err(io::Error::other("Invalid deadline\nUse YYYY-MM-DD"))
        });
        let (rows, paging) = snapshot(&browser, 24, 2);
        assert_eq!(rows[1], "Invalid deadline  NORMAL");
        assert!(paging.more);
        browser.key(PageDown, paging.page_height, paging.more, &load);
        browser.key(Char('i'), 1, false, &load);
        let (rows, paging) = snapshot(&browser, 24, 2);
        assert_eq!(rows[1], "Use YYYY-MM-DD    INSERT");
        assert!(!paging.more);
    }
}
