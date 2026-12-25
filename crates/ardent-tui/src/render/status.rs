//! Reserve the bottom of the terminal for feedback from the current operation.
use std::borrow::Cow;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph};

use super::{Paging, description_page, page, wrapped, wrapped_page};
use crate::keymap::{Action, Context};
use crate::{Browser, Focus, Screen};

pub(super) fn draw(
    frame: &mut Frame<'_>,
    screen: Rect,
    browser: &Browser,
) -> (Rect, Option<Paging>) {
    if screen.is_empty() {
        return (screen, None);
    }
    let problem = problem(browser);
    let editor = browser
        .property_cursor()
        .and_then(|cursor| cursor.draft.as_ref())
        .filter(|draft| draft.confirmation_question().is_none());
    let mode = editor
        .filter(|draft| problem.is_some() || (draft.hint.is_some() && !draft.saving()))
        .and_then(|draft| draft.mode_label())
        .filter(|mode| usize::from(screen.width) > mode.len() + 1);
    let bar = StatusBar {
        screen,
        labels: status_labels(browser, mode, screen.width),
    };
    if screen.height == 1
        && bar.labels.width() == 0
        && problem.is_none()
        && browser.messages().next().is_none()
    {
        return (screen, None);
    }
    if let Some(menu) = browser.row_menu() {
        let (panes, message) = bar.reserve(frame, 1, Color::White);
        frame.render_widget(menu.status(message.width.into()), message);
        return (panes, None);
    }
    if let Some(run) = &browser.property_command {
        let (panes, paging) = bar.paged_help(frame, &run.status(), run.scroll, wrapped_page);
        return (panes, Some(paging));
    }
    let pending = browser.pending_action.as_ref().and_then(|op| op.status());
    if problem.is_none()
        && let Some(review) = editor.and_then(|draft| draft.replacement_review())
        && let Some(cursor) = browser.property_cursor()
    {
        let text = format!("Enter apply · Esc cancel\n{review}");
        let (panes, paging) = bar.paged_help(frame, &text, cursor.error_scroll, wrapped_page);
        return (panes, Some(paging));
    }
    let activity = pending.or_else(|| {
        editor.map(|draft| {
            if draft.saving() {
                "Saving…"
            } else {
                draft
                    .preview_status()
                    .or(draft.hint.as_deref())
                    .or_else(|| draft.mode_label())
                    .unwrap_or("Editing")
            }
        })
    });
    let startup = browser.startup.as_ref().map(|state| state.status());
    let explorer = browser.focus == Focus::Explorer;
    if !explorer
        && problem.is_none()
        && activity.is_none()
        && let Some(Screen::Outline(page)) = browser.screen()
        && let Some(draft) = &page.create
        && let Some(help) = draft.argument_help()
    {
        let (panes, paging) = bar.paged_help(frame, &help, draft.status_scroll, description_page);
        return (panes, (browser.focus == Focus::Outline).then_some(paging));
    }
    let composing = browser.bar_input().is_some();
    let notice = browser.agent_notice();
    let text = problem
        .as_ref()
        .map(|(text, _, _)| text.as_ref())
        .or(activity)
        .or_else(|| browser.confirmation.as_ref().map(|(text, _)| text.as_str()))
        .or(notice.as_deref().filter(|_| !composing))
        .or(startup.as_deref());
    let diagnostics = || {
        browser
            .messages()
            .filter(|message| Some(*message) != text)
            .chain(browser.list.update_notice.as_deref())
    };
    let include_diagnostics = explorer
        || composing
        || text.is_none()
        || (editor.is_some() && browser.theme.diagnostic.is_some());
    let width = bar.width();
    let limit = usize::from((screen.height / 3).max(1));
    let rows = || {
        notice
            .as_deref()
            .filter(|_| composing)
            .into_iter()
            .chain(text)
            .chain(diagnostics().take_while(|_| include_diagnostics))
            .chain(browser.command_hint().filter(|_| composing))
            .flat_map(|message| wrapped(message, width))
    };
    let message_rows = rows().take(limit).count();
    if message_rows == 0 && bar.labels.width() == 0 && composing {
        return (screen, None);
    }
    let height = message_rows.max(1) as u16;
    let color = if problem.is_some() || (text.is_none() && browser.messages().next().is_some()) {
        Color::LightRed
    } else {
        Color::White
    };
    let (panes, message) = bar.reserve(frame, height, color);
    let (scroll, pages_here) = match &problem {
        _ if explorer && browser.dialog.as_ref().is_none_or(|d| d.minimized) => {
            (browser.diagnostic_scroll, true)
        }
        _ if browser.dialog.as_ref().is_some_and(|d| !d.minimized)
            && rows().nth(usize::from(height)).is_none() =>
        {
            (0, false)
        }
        Some((_, scroll, pages)) => (*scroll, *pages),
        None => (0, false),
    };
    let mut visible = rows().skip(scroll).peekable();
    let paging = if scroll > 0 && visible.peek().is_none() {
        let last = rows().count().saturating_sub(usize::from(height));
        let mut paging = page(frame, message, rows().skip(last).map(Line::from));
        paging.first_row = Some(last);
        paging
    } else {
        page(frame, message, visible.map(Line::from))
    };
    (panes, pages_here.then_some(paging))
}

fn status_labels(browser: &Browser, mode: Option<&str>, width: u16) -> Line<'static> {
    let mut labels = Line::default();
    if let Some(mode) = mode {
        labels.push_span(format!(" {mode}").white());
    }
    let Some(Screen::Outline(page)) = browser.screen() else {
        return labels;
    };
    let count = page.error_count();
    if count == 0 {
        return labels;
    }
    let key = browser
        .can_browse_errors()
        .then(|| {
            browser
                .keymap
                .primary_key(browser.context(), Action::BrowseErrors)
        })
        .flatten();
    let prefix = key.as_deref().unwrap_or("Errors");
    let compact = format!(" {count}");
    if labels.width() + compact.len() >= usize::from(width) {
        labels = Line::default();
    }
    for badge in [format!(" {prefix}: {count}"), compact] {
        let badge = badge.red();
        if labels.width() + badge.width() < usize::from(width) {
            labels.push_span(badge);
            break;
        }
    }
    labels
}

struct StatusBar {
    screen: Rect,
    labels: Line<'static>,
}

impl StatusBar {
    fn width(&self) -> usize {
        usize::from(self.screen.width) - self.labels.width()
    }

    fn reserve(self, frame: &mut Frame<'_>, height: u16, color: Color) -> (Rect, Rect) {
        let [panes, bar] = Layout::vertical([
            Constraint::Min(u16::from(self.screen.height > 1)),
            Constraint::Length(height),
        ])
        .areas(self.screen);
        frame.render_widget(Block::default().bg(Color::DarkGray).fg(color), bar);
        let message = Rect {
            width: self.width() as u16,
            ..bar
        };
        let labels = Rect::new(message.right(), bar.y, self.labels.width() as u16, 1);
        frame.render_widget(self.labels, labels);
        (panes, message)
    }

    fn paged_help(
        self,
        frame: &mut Frame<'_>,
        help: &str,
        scroll: usize,
        paginate: impl Fn(&str, usize, usize, usize) -> (Vec<Line<'static>>, Paging),
    ) -> (Rect, Paging) {
        let width = self.width();
        let limit = usize::from((self.screen.height / 3).max(1));
        let (first, paging) = paginate(help, width, limit, 0);
        let (lines, mut paging, height) = if paging.more {
            let (lines, page) = paginate(&format!("PgUp/PgDn help · {help}"), width, limit, scroll);
            (lines, page, limit)
        } else {
            let height = first.len().max(1);
            (first, paging, height)
        };
        paging.page_height = height;
        let (panes, message) = self.reserve(frame, height as u16, Color::White);
        frame.render_widget(Paragraph::new(lines), message);
        (panes, paging)
    }
}

fn problem(browser: &Browser) -> Option<(Cow<'_, str>, usize, bool)> {
    if let Some(dialog) = browser.dialog.as_ref().filter(|dialog| !dialog.minimized) {
        return dialog.problem().map(|(message, scroll)| {
            (
                crate::project_dialog::review_text(message).into(),
                scroll,
                true,
            )
        });
    }
    if browser.pending_tag.is_some() {
        return Some(("Checking tag…".into(), 0, false));
    }
    if browser.reading_tag_choices() {
        return Some(("Loading tag choices… Esc cancels.".into(), 0, false));
    }
    if matches!(browser.screen(), Some(Screen::Unavailable { .. }))
        && let Some(cursor) = browser.property_cursor()
        && let Some(error) = &cursor.error
    {
        return Some((error.into(), cursor.error_scroll, true));
    }
    if let Some(Screen::Outline(open)) = browser.screen() {
        if let Some(draft) = &open.create
            && let Some(error) = &draft.error
        {
            return Some((
                error.into(),
                draft.status_scroll,
                browser.focus == Focus::Outline,
            ));
        }
        if let Some(cursor) = &open.cursor
            && let Some(error) = &cursor.error
        {
            return Some((
                error.into(),
                cursor.error_scroll,
                browser.focus != Focus::Explorer,
            ));
        }
        let node = &open.document.outline.nodes[open.tree.selected];
        if node
            .source_range()
            .is_some_and(|range| open.document.bytes.get(range).is_none())
        {
            return Some(("Invalid source range".into(), 0, false));
        }
    }
    if let Some(failure) = browser
        .open_path()
        .and_then(|path| browser.refresh_failures.get(path))
    {
        use Action::{CreateChild, MoveSiblingDown, MoveSiblingUp};
        let (message, commands) = if failure.verb == ardent_core::tags::ActionVerb::MoveNode {
            (
                "Subtree moved.",
                [MoveSiblingDown, MoveSiblingUp, CreateChild],
            )
        } else {
            (
                "Child created.",
                [CreateChild, MoveSiblingDown, MoveSiblingUp],
            )
        };
        let retry = commands
            .into_iter()
            .map(|action| browser.keymap.keys(Context::Outline, action))
            .find(|keys| !keys.is_empty())
            .map_or_else(
                || "Run ardent sync and reopen the browser.".to_owned(),
                |keys| format!("Press {keys} in Outline to retry refresh."),
            );
        let text = format!("{message} {retry}\n{}", failure.error);
        return Some((
            text.into(),
            failure.scroll,
            browser.focus == Focus::Outline && browser.property_cursor().is_none(),
        ));
    }
    if let Some(Screen::Unavailable {
        message, scroll, ..
    }) = browser.screen()
        && browser.focus != Focus::Explorer
    {
        return Some((message.as_str().into(), *scroll, true));
    }
    browser
        .closed_draft_message
        .as_deref()
        .filter(|_| browser.focus != Focus::Explorer)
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
    fn error_count_stays_red_at_the_right_edge_and_follows_the_binding() {
        use crate::keymap::Keymap;
        use ardent_core::config::BrowserPreferences;
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        let mut browser = Browser::new(files(None));
        browser.enter(&|_| {
            let mut doc = editing_document("invalid")?;
            for i in 0..14 {
                doc.invariant_failures
                    .insert(("notes.md".into(), format!("rule{i}")), "Check name".into());
            }
            doc.diagnostics = vec!["A long message that wraps onto the next line".into()];
            Ok(doc)
        });
        let mut terminal = Terminal::new(TestBackend::new(24, 6)).expect("test terminal");
        terminal
            .draw(|frame| {
                draw(frame, frame.area(), &browser);
            })
            .expect("draw status");
        let buffer = terminal.backend().buffer();
        for (x, c) in (19..24).zip("E: 14".chars()) {
            let cell = &buffer[(x, 4)];
            assert_eq!(cell.symbol(), c.to_string());
            assert_eq!(cell.fg, Color::Red);
        }
        for (key, expected) in [("B", "B: 14"), ("[]", "Errors: 14")] {
            let prefs = BrowserPreferences::from_yaml(&format!(
                "schema: 1\nbrowser: {{keymap: {{outline: {{show_errors: {key}}}}}}}"
            ))
            .expect("preferences");
            browser.keymap = Keymap::new(&prefs).expect("keymap");
            assert!(snapshot(&browser, 24, 6).0[4].ends_with(expected));
        }
        assert!(snapshot(&browser, 8, 6).0[4].ends_with(" 14"));
        assert_eq!(
            status_labels(&browser, Some("INSERT"), 9).to_string(),
            " 14"
        );
        assert_eq!(
            status_labels(&browser, Some("INSERT"), 11).to_string(),
            " INSERT 14"
        );
    }

    #[test]
    fn rejected_inline_value_shows_the_vim_mode_while_paging_its_error() {
        let load = |_: &str| editing_document("invalid");
        let mut browser = Browser::new(files(None));
        browser.property_editor = crate::PropertyEditor::Vim;
        browser.enter(&load);
        for key in [Down, Tab, Down, Char('e')] {
            browser.key(key, 1, false, &load);
        }
        let Screen::Outline(page) = &mut browser.opened.as_mut().expect("open file").screen else {
            unreachable!("expected outline");
        };
        let draft = page
            .cursor
            .as_mut()
            .and_then(|cursor| cursor.draft.as_mut())
            .expect("inline draft");
        draft.hint = Some("YYYY-MM-DD".into());
        assert_eq!(snapshot(&browser, 24, 2).0[1], "YYYY-MM-DD        NORMAL");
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
