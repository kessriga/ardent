//! Resolve a terminal event in the focused pane before moving or editing the document.

use std::io;
use std::sync::{Weak, mpsc::Receiver};

use ardent_core::properties::EditTarget;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::keymap::{Action, Context};
use crate::render::{Paging, source};
use crate::{Browser, Document, Focus, Screen};

impl Browser {
    pub(super) fn context(&self) -> Context {
        match self.focus {
            Focus::Explorer => Context::Explorer,
            Focus::Source => Context::Source,
            Focus::Outline if self.typing() => Context::Editor,
            Focus::Outline if self.property_cursor().is_some() => Context::Properties,
            Focus::Outline => Context::Outline,
        }
    }

    /// Returns true when this event closes the browser.
    pub(super) fn handle_key(
        &mut self,
        mut key: KeyEvent,
        frame: &Paging,
        load: &impl Fn(&str) -> io::Result<Document>,
        submit: impl FnOnce(&EditTarget, &str, Weak<()>) -> io::Result<Receiver<io::Result<()>>>,
    ) -> bool {
        // Enhanced keyboard protocols may report Shift and a lowercase letter separately.
        if key.modifiers.contains(KeyModifiers::SHIFT)
            && let KeyCode::Char(ch) = key.code
            && ch.is_ascii_alphabetic()
        {
            key.code = KeyCode::Char(ch.to_ascii_uppercase());
        }
        let context = self.context();
        let plain = (key.modifiers - KeyModifiers::SHIFT).is_empty();
        if (key.modifiers == KeyModifiers::CONTROL && key.code == KeyCode::Char('c'))
            || (context != Context::Editor && plain && key.code == KeyCode::Char('q'))
        {
            return true;
        }
        let action = self.keymap.resolve(context, key);
        match action {
            Some(Action::FocusExplorer) => self.set_focus(Focus::Explorer),
            Some(Action::FocusLastRight) => self.set_focus(self.last_right),
            Some(Action::FocusSource) => self.set_focus(Focus::Source),
            Some(Action::FocusOutline) => self.set_focus(Focus::Outline),
            Some(Action::SwitchFocus) => self.set_focus(if self.focus == Focus::Explorer {
                self.last_right
            } else {
                Focus::Explorer
            }),
            Some(Action::MinimizeNeighbor) if matches!(self.screen(), Some(Screen::Outline(_))) => {
                self.minimized = match (self.minimized, self.focus) {
                    (None, Focus::Outline) => Some(Focus::Source),
                    (None, Focus::Source) => Some(Focus::Outline),
                    _ => None,
                };
            }
            Some(action @ (Action::PageUp | Action::PageDown)) if context == Context::Editor => {
                if self
                    .property_cursor()
                    .is_some_and(|cursor| cursor.error.is_some())
                {
                    self.navigate(action, frame);
                }
                self.cancel_pending_operator();
            }
            _ if context == Context::Editor && plain => {
                self.edit_key(key.code, submit);
            }
            _ if context == Context::Editor => self.cancel_pending_operator(),
            _ if key.modifiers.is_empty() && key.code == KeyCode::Esc => {
                if !self.edit_key(KeyCode::Esc, submit) {
                    self.close();
                }
            }
            Some(Action::Edit) => {
                self.edit_key(KeyCode::Char('e'), submit);
            }
            Some(action @ (Action::Previous | Action::Next)) if context == Context::Properties => {
                let key = if action == Action::Next {
                    KeyCode::Down
                } else {
                    KeyCode::Up
                };
                self.edit_key(key, submit);
            }
            Some(Action::Open) if self.focus == Focus::Explorer => self.enter(load),
            Some(action) => self.navigate(action, frame),
            None => {}
        }
        false
    }

    fn set_focus(&mut self, target: Focus) {
        if self.focus == target
            || self.opened.is_none()
            || (target == Focus::Source && !matches!(self.screen(), Some(Screen::Outline(_))))
        {
            return;
        }
        self.cancel_pending_operator();
        if target != Focus::Explorer {
            self.last_right = target;
            if self.minimized == Some(target) {
                self.minimized = None;
            }
        }
        self.focus = target;
    }

    fn navigate(&mut self, action: Action, frame: &Paging) {
        let paging = matches!(action, Action::PageUp | Action::PageDown);
        if self.focus == Focus::Explorer {
            if paging {
                scroll(&mut self.diagnostic_scroll, action, frame);
            } else {
                self.explorer.navigate(action);
            }
            return;
        }
        let Some(file) = self.opened.as_mut() else {
            return;
        };
        let page = match &mut file.screen {
            Screen::Outline(page) => page,
            Screen::Unavailable { scroll: offset, .. } => {
                if paging {
                    scroll(offset, action, frame);
                }
                return;
            }
        };
        if let Some(cursor) = &mut page.cursor
            && cursor.error.is_some()
        {
            if paging {
                scroll(&mut cursor.error_scroll, action, frame);
                return;
            }
            if self.focus == Focus::Source {
                return;
            }
        }
        if self.focus == Focus::Source {
            let motion = match action {
                Action::Left => source::Motion::Left,
                Action::Right => source::Motion::Right,
                Action::Previous => source::Motion::Up,
                Action::Next => source::Motion::Down,
                Action::HalfPageUp => source::Motion::HalfUp,
                Action::HalfPageDown => source::Motion::HalfDown,
                Action::PageUp => source::Motion::PageUp,
                Action::PageDown => source::Motion::PageDown,
                _ => return,
            };
            source::navigate(page, frame.width, frame.page_height, motion);
        } else if paging {
            if frame.page_height == 0 || frame.width == 0 {
                return;
            }
            if let Some(top) = frame.source_top {
                page.scroll = top;
            }
            scroll(&mut page.scroll, action, frame);
            source::remember_top(page, frame.width);
        } else {
            let old = page.tree.selected;
            page.tree.navigate(action);
            if old != page.tree.selected {
                page.scroll = 0;
                page.reading = Default::default();
            }
        }
    }

    #[cfg(test)]
    pub(super) fn key(
        &mut self,
        key: KeyCode,
        height: usize,
        more: bool,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) {
        let frame = Paging {
            page_height: height,
            more,
            width: 32,
            source_top: None,
        };
        self.handle_key(KeyEvent::from(key), &frame, load, |_, _, _| {
            Err(io::Error::other("no save callback in navigation test"))
        });
    }
}

fn scroll(offset: &mut usize, action: Action, frame: &Paging) {
    if action == Action::PageUp {
        *offset = offset.saturating_sub(frame.page_height);
    } else if frame.more {
        *offset = offset.saturating_add(frame.page_height);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render;
    use crate::tests::{editing_document, files};

    #[test]
    fn direction_keys_preserve_edit_and_restore_minimized_neighbor() {
        let load = |_: &str| editing_document("pay bill");
        let mut browser = Browser::new(files(None));
        browser.property_editor = crate::PropertyEditor::Vim;
        let press = |browser: &mut Browser, code, modifiers| {
            assert!(!browser.handle_key(
                KeyEvent::new(code, modifiers),
                &Paging::default(),
                &load,
                |_, _, _| Err(io::Error::other("unexpected save"))
            ));
        };
        use KeyCode::{Char, Down};
        let plain = KeyModifiers::NONE;
        let ctrl = KeyModifiers::CONTROL;
        press(&mut browser, Char('l'), ctrl);
        assert_eq!(browser.focus, Focus::Explorer);
        browser.enter(&load);
        for key in [Down, Char('e'), Char('j'), Char('e'), Char('i'), Char('X')] {
            press(&mut browser, key, plain);
        }
        press(&mut browser, Char('j'), ctrl);
        assert_eq!(browser.focus, Focus::Source);
        press(&mut browser, Char('m'), plain);
        for width in [59, 60] {
            let rows = render::snapshot(&browser, width, 16).0;
            assert!(rows.iter().any(|row| row.contains("Outline (minimized)")));
            assert_eq!(rows.iter().any(|row| row.contains("Explorer")), width >= 60);
        }
        press(&mut browser, Char('m'), plain);
        assert_eq!(browser.minimized, None);
        press(&mut browser, Char('m'), plain);
        for (key, focus) in [
            ('h', Focus::Explorer),
            ('l', Focus::Source),
            ('k', Focus::Outline),
        ] {
            press(&mut browser, Char(key), ctrl);
            assert_eq!(browser.focus, focus);
        }
        assert_eq!(browser.minimized, None);
        let draft = browser
            .property_cursor()
            .and_then(|c| c.draft.as_ref())
            .expect("suspended draft");
        assert_eq!(
            (draft.text.as_str(), draft.caret, draft.mode_label()),
            ("Xpay bill", 1, Some("INSERT"))
        );
    }
    #[test]
    fn shifted_letter_events_and_invalid_motions_do_not_dispatch_plain_commands() {
        let load = |_: &str| editing_document("pay bill");
        let mut browser = Browser::new(files(None));
        browser.property_editor = crate::PropertyEditor::Vim;
        browser.enter(&load);
        let press = |browser: &mut Browser, code, modifiers| {
            assert!(!browser.handle_key(
                KeyEvent::new(code, modifiers),
                &Paging::default(),
                &load,
                |_, _, _| Err(io::Error::other("invalid value"))
            ));
        };
        use KeyCode::{Char, Down, Enter, Esc};
        let plain = KeyModifiers::NONE;
        press(&mut browser, Char('q'), KeyModifiers::SHIFT);
        for key in [Down, Char('m'), Char('e'), Char('j'), Char('e'), Char('d')] {
            press(&mut browser, key, plain);
        }
        press(&mut browser, Char('x'), KeyModifiers::CONTROL);
        press(&mut browser, Char('w'), plain);
        press(&mut browser, Char('a'), KeyModifiers::SHIFT);
        press(&mut browser, Char('x'), KeyModifiers::SHIFT);
        let draft = browser
            .property_cursor()
            .and_then(|c| c.draft.as_ref())
            .expect("value");
        assert_eq!(draft.text, "pay billX");
        assert!(
            render::snapshot(&browser, 24, 4)
                .0
                .iter()
                .any(|row| row.contains("INSERT"))
        );
        press(&mut browser, Esc, plain);
        press(&mut browser, Enter, plain);
        let rows = render::snapshot(&browser, 50, 16).0;
        assert!(
            rows.iter().any(|row| row.contains("invalid value")),
            "{rows:?}"
        );
    }
}
