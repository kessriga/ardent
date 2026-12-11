//! Draw a multiline argument or formula above the browser panes.
use std::borrow::Cow;
use std::collections::VecDeque;

use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Paragraph};

use super::{Paging, printable, styled_rows};
use crate::editor::Draft;
use crate::keymap::{Action, Context, Keymap};
use crate::text_viewer::TextViewer;

pub(super) fn draw(
    frame: &mut Frame<'_>,
    screen: Rect,
    draft: &Draft,
    name: &str,
    show_key_hints: bool,
) {
    let inner = window(frame, screen, &printable(name), Color::Cyan);
    let body = if show_key_hints {
        let status = draft.edit_status(inner.width.saturating_sub(1).into());
        super::pane_hints::footer(frame, inner, [status], 1)
    } else {
        inner
    };
    frame.render_widget(Paragraph::new(visible_lines(draft, body)), body);
}

pub(super) fn draw_viewer(
    frame: &mut Frame<'_>,
    screen: Rect,
    viewer: &TextViewer,
    keymap: &Keymap,
) -> Paging {
    let inner = window(
        frame,
        screen,
        &format!("View {}", viewer.title),
        Color::Cyan,
    )
    .inner(Margin::new(1, 0));
    let hints = [
        Some("Esc close".into()),
        keymap.hint(
            Context::Properties,
            &[Action::Next, Action::Previous],
            "scroll",
        ),
        keymap.hint(
            Context::Properties,
            &[Action::PageUp, Action::PageDown],
            "page",
        ),
    ];
    let body = super::pane_hints::aligned_footer(frame, inner, hints.into_iter().flatten(), 1);
    let (rows, page) = super::source::indexed_page(
        &viewer.index,
        &viewer.text,
        body.width.into(),
        body.height.into(),
        viewer.scroll,
    );
    frame.render_widget(Paragraph::new(rows), body);
    page
}

fn window(frame: &mut Frame<'_>, screen: Rect, title: &str, color: Color) -> Rect {
    let width = (screen.width - (screen.width / 8).min(16))
        .div_ceil(2)
        .max(20)
        .min(screen.width);
    let height = (screen.height - screen.height / 4)
        .div_ceil(2)
        .max(5)
        .min(screen.height);
    let area = Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, area);
    if area.height < 3 || area.width < 3 {
        return area;
    }
    let block = Block::bordered()
        .border_style(Style::default().fg(color))
        .title(format!("─ {title} "));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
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
    use ardent_core::actions::ArgumentEditor;
    use ardent_core::properties::EditKind;
    use std::io;

    use ardent_core::config::PropertyEditor;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::render::{Paging, draw, snapshot};
    use crate::tests::{editing_document, files};
    use crate::{Browser, Focus};

    #[test]
    fn text_viewer_wraps_inside_one_cell_of_padding_on_each_side() {
        let mut browser = Browser::new(files(None));
        let text = "x".repeat(90);
        browser.text_viewer = Some(TextViewer::new("reason", [text.as_str()].into_iter()));
        for width in [44, 80] {
            let (screen, page) = snapshot(&browser, width, 32);
            let line = format!("│ {} │", "x".repeat(page.width));
            assert!(screen.iter().any(|row| row.contains(&line)), "{screen:?}");
            assert!(
                screen.iter().any(|row| row.contains("│ Esc close")),
                "{screen:?}"
            );
        }
    }

    #[test]
    fn multiline_footer_shows_the_active_vim_mode_before_the_shortcuts() {
        use KeyCode::{Char, Down, Esc};
        let load = |_: &str| {
            let mut doc = editing_document("0")?;
            let target = doc.edits.get_mut(&(1, 2)).expect("writable row");
            target.kind = EditKind::Source {
                revision: doc.action_revision.clone(),
                editor: ArgumentEditor::Multiline,
            };
            target.original = "1 +\r\n  2".into();
            Ok(doc)
        };
        let footer = |browser: &Browser| {
            let (screen, _) = snapshot(browser, 80, 24);
            // The centered 35-by-9 window occupies columns 22..57 and rows 7..16.
            assert_eq!(screen[7].chars().nth(22), Some('┌'));
            assert_eq!(screen[7].chars().nth(56), Some('┐'));
            assert_eq!(screen[15].chars().nth(22), Some('└'));
            assert_eq!(screen[15].chars().nth(56), Some('┘'));
            screen[14]
                .chars()
                .skip(23)
                .take(33)
                .collect::<String>()
                .trim_end()
                .to_owned()
        };
        for preset in [PropertyEditor::Standard, PropertyEditor::Vim] {
            let mut browser = Browser::new(files(None));
            browser.property_editor = preset;
            browser.enter(&load);
            let press = |browser: &mut Browser, key| browser.key(key, 4, false, &load);
            for key in [Char('?'), Down, KeyCode::Tab, Down, Char('e')] {
                press(&mut browser, key);
            }
            if preset == PropertyEditor::Standard {
                assert_eq!(footer(&browser), " Enter save | Esc cancel");
                press(&mut browser, Char('?'));
                assert!(browser.show_key_hints);
                assert!(
                    browser
                        .property_cursor()
                        .and_then(|c| c.draft.as_ref())
                        .expect("multiline draft")
                        .text
                        .contains('?')
                );
                press(&mut browser, KeyCode::Backspace);
                press(&mut browser, Char('3'));
            } else {
                assert_eq!(footer(&browser), " NORMAL | Esc cancel | Enter save");
                for c in ['j', 'k', 'A', '3'] {
                    press(&mut browser, Char(c));
                }
                assert_eq!(footer(&browser), " INSERT | Enter save");
                press(&mut browser, Esc);
                assert_eq!(footer(&browser), " NORMAL | Esc cancel | Enter save");
                for c in ['j', 'I', '4'] {
                    press(&mut browser, Char(c));
                }
                press(&mut browser, Esc);
            }
            let draft = browser
                .property_cursor()
                .and_then(|c| c.draft.as_ref())
                .expect("active draft");
            assert_eq!(
                draft.text,
                if preset == PropertyEditor::Standard {
                    "1 +\r\n  23"
                } else {
                    "1 +3\r\n  42"
                }
            );
            press(&mut browser, Esc);
            assert!(!browser.typing());
        }
    }

    #[test]
    fn multiline_draft_wraps_and_keeps_focus_until_saved_or_cancelled()
    -> Result<(), Box<dyn std::error::Error>> {
        use KeyCode::{BackTab, Char, Down, End, Enter, Esc, Home, Left};
        let expression = format!("{}last", "x + ".repeat(80));
        let load = |_: &str| {
            let mut doc = editing_document("0")?;
            let target = doc.edits.get_mut(&(1, 2)).expect("writable row");
            target.kind = EditKind::Source {
                revision: doc.action_revision.clone(),
                editor: ArgumentEditor::Multiline,
            };
            target.row_name = "count".into();
            target.original = expression.clone();
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, KeyCode::Tab, Down, Char('e'), BackTab] {
            browser.key(key, 4, false, &load);
        }
        assert_eq!(browser.focus, Focus::Outline);
        for width in [45, 90] {
            let (screen, _) = snapshot(&browser, width, 10);
            assert!(screen.iter().any(|s| s.contains("┌─ count ")));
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
                .last()
                .expect("message bar")
                .contains("invalid expression")
        );
        assert_eq!(screen.join("\n").matches("invalid expression").count(), 1);
        browser.key(Esc, 4, false, &load);
        let (screen, _) = snapshot(&browser, 90, 18);
        assert!(screen.iter().all(|line| !line.contains("┌─ count ")));
        assert_eq!(browser.property_cursor().expect("selected property").row, 1);
        Ok(())
    }
}
