//! Resolve a terminal event in the focused pane before moving or editing the document.

use std::io;
use std::sync::{Weak, mpsc::Receiver};

use ardent_core::actions::MoveDirection;
use ardent_core::properties::EditTarget;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::editor::PropertyList;
use crate::keymap::{self, Action, Context};
use crate::render::{Paging, source};
use crate::{Browser, Document, Focus, Screen};

impl Browser {
    pub(super) fn context(&self) -> Context {
        match self.focus {
            Focus::Explorer => Context::Explorer,
            _ if self.typing() => Context::Editor,
            _ if self.property_cursor().is_some_and(|cursor| {
                cursor.list == PropertyList::Modal || !cursor.inspections.is_empty()
            }) =>
            {
                Context::Inspector
            }
            _ if self.property_cursor().is_some() => Context::Properties,
            Focus::Source => Context::Source,
            Focus::Outline => Context::Outline,
        }
    }

    /// Returns true when this event closes the browser.
    pub(super) fn handle_key(
        &mut self,
        event: KeyEvent,
        frame: &Paging,
        load: &impl Fn(&str) -> io::Result<Document>,
        submit: impl FnOnce(
            &EditTarget,
            &str,
            Weak<()>,
        ) -> io::Result<Receiver<io::Result<Option<String>>>>,
    ) -> bool {
        let key = keymap::normalize_event(event);
        let context = self.context();
        let plain = (key.modifiers - KeyModifiers::SHIFT).is_empty();
        if key.modifiers == KeyModifiers::CONTROL && key.code == KeyCode::Char('c') {
            return true;
        }
        if self.menu_input(key) || self.command_input(key, frame) {
            return false;
        }
        if self.viewer_key(key, frame)
            || self.queue_property_lookup_key(key)
            || self.dialog_key(key, frame, load)
            || self.agent_draft_key(key, load)
        {
            return false;
        }
        if self
            .property_cursor()
            .is_some_and(|cursor| cursor.confirming_change())
        {
            match (plain, key.code) {
                (true, KeyCode::Enter) if !frame.more => {
                    self.edit_key(KeyCode::Enter, submit);
                }
                (true, KeyCode::Esc) => {
                    self.edit_key(KeyCode::Esc, submit);
                }
                _ => {
                    if let Some(action @ (Action::PageUp | Action::PageDown)) =
                        self.keymap.resolve(context, key)
                    {
                        self.navigate(action, frame);
                    }
                }
            }
            return false;
        }
        if let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen)
            && let Some(input) = page.tag_input.as_mut().filter(|input| input.deleting())
        {
            if let Some(action @ (Action::PageUp | Action::PageDown)) =
                self.keymap.resolve(context, key)
            {
                scroll(&mut input.confirmation_scroll, action, frame);
            } else if plain
                && (key.code == KeyCode::Esc || (key.code == KeyCode::Enter && !frame.more))
            {
                self.handle_tag_key(key, context, load);
            }
            return false;
        }
        if self.focus == Focus::Outline && self.create_key(key, frame) {
            return false;
        }
        if self.handle_command_key(key, context, load) || self.handle_tag_key(key, context, load) {
            return false;
        }
        if plain && key.code == KeyCode::Char('q') && context != Context::Editor {
            if matches!(context, Context::Properties | Context::Inspector)
                && let Some(Screen::Outline(page)) =
                    self.opened.as_mut().map(|file| &mut file.screen)
            {
                page.cursor = None;
                return false;
            }
            return true;
        }
        if context == Context::Editor
            && self
                .property_cursor()
                .and_then(|cursor| cursor.draft.as_ref()?.value_choices())
                .is_some()
            && let Some(direction) = crate::value_choices::navigation_key(key)
        {
            self.edit_key(direction, submit);
            return false;
        }
        let action = self.keymap.resolve(context, key);
        if action == Some(Action::BrowseSettings) {
            return self.cycle_settings();
        }
        if self.is_single_file()
            && matches!(
                action,
                Some(
                    Action::CreateChild
                        | Action::MoveSiblingDown
                        | Action::MoveSiblingUp
                        | Action::AskAgent
                        | Action::ComposeAgent
                        | Action::SemanticRename
                        | Action::ShowActions
                        | Action::Delete
                        | Action::AddProperty
                )
            )
        {
            return false;
        }
        if action == Some(Action::ViewText)
            && matches!(context, Context::Properties | Context::Inspector)
        {
            if let Some(Screen::Outline(page)) = self.screen()
                && let Some(cursor) = self
                    .property_cursor()
                    .filter(|c| c.error.is_none() && c.draft.is_none())
            {
                self.text_viewer = page.property_text_viewer(cursor);
            }
            return false;
        }
        if action == Some(Action::ToggleHints) {
            self.show_key_hints = !self.show_key_hints;
            return false;
        }
        if matches!(context, Context::Properties | Context::Inspector) {
            let edit = match action {
                Some(Action::AppendListItem) => Some('a'),
                Some(Action::AddProperty) => Some('o'),
                Some(Action::DeleteProperty) => Some('d'),
                Some(Action::UnsetValue) => Some('x'),
                _ => None,
            };
            if let Some(key) = edit {
                self.edit_key(KeyCode::Char(key), submit);
                return false;
            }
        }
        let cursor = self.property_cursor();
        if action == Some(Action::RunCommand)
            && cursor
                .is_none_or(|c| c.draft.is_none() && c.inspections.is_empty() && c.error.is_none())
        {
            self.open_command_menu();
            return false;
        }
        let inspecting = cursor.is_some_and(|c| !c.inspections.is_empty());
        let list_modal = inspecting
            || cursor.is_some_and(|c| c.list == PropertyList::Modal || c.confirming_change());
        let multiline = cursor
            .and_then(|cursor| cursor.draft.as_ref())
            .is_some_and(|draft| draft.multiline_name().is_some());
        if multiline && key.code == KeyCode::Enter && key.modifiers == KeyModifiers::ALT {
            self.edit_key(KeyCode::Char('\n'), submit);
            return false;
        }
        let action = action.filter(|action| match action {
            Action::Previous
            | Action::Next
            | Action::ShowProperties
            | Action::ShowTag
            | Action::Edit => !multiline,
            Action::Fold | Action::Unfold if context == Context::Properties => true,
            Action::Fold | Action::Unfold | Action::ToggleGroup | Action::ToggleGroups
                if context == Context::Inspector =>
            {
                true
            }
            Action::PageUp | Action::PageDown => true,
            _ => !multiline && !list_modal,
        });
        if matches!(context, Context::Inspector | Context::Properties)
            && cursor.is_some_and(|cursor| cursor.error.is_none())
            && let Some(
                action @ (Action::Fold
                | Action::Unfold
                | Action::ToggleGroup
                | Action::ToggleGroups
                | Action::Previous
                | Action::Next),
            ) = action
            && let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen)
        {
            if context == Context::Inspector || page.inline_field_navigation(action) {
                page.navigate_property(action);
            }
            return false;
        }
        if inspecting && context == Context::Inspector && action == Some(Action::Edit) {
            self.edit_key(KeyCode::Char('e'), submit);
            return false;
        }
        if inspecting && context == Context::Inspector {
            let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen)
            else {
                return false;
            };
            if action == Some(Action::ShowProperties) {
                page.show_properties();
            } else if action == Some(Action::ShowTag) {
                page.show_tag();
            } else if let Some(cursor) = &mut page.cursor
                && let Some(inspection) = cursor.inspections.last_mut()
            {
                match action {
                    _ if key.code == KeyCode::Esc && key.modifiers.is_empty() => {
                        cursor.inspections.pop();
                        if cursor.inspections.is_empty() && page.document.is_declaration_catalog() {
                            page.cursor = None;
                        }
                    }
                    Some(action @ (Action::PageUp | Action::PageDown)) => {
                        if cursor.error.is_some() {
                            scroll(&mut cursor.error_scroll, action, frame);
                        } else {
                            scroll(&mut inspection.value.scroll, action, frame);
                        }
                    }
                    _ => {}
                }
            }
            return false;
        }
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
                    .is_some_and(|cursor| cursor.pages_editor_feedback())
                {
                    self.navigate(action, frame);
                }
                self.cancel_pending_operator();
            }
            _ if context == Context::Editor && plain => {
                self.edit_key(key.code, submit);
            }
            // Windows reports AltGr text as a printable character with both Ctrl and Alt set.
            None if context == Context::Editor
                && (event.modifiers - KeyModifiers::SHIFT)
                    == (KeyModifiers::CONTROL | KeyModifiers::ALT)
                && matches!(event.code, KeyCode::Char(c) if !c.is_control())
                && self
                    .property_cursor()
                    .and_then(|cursor| cursor.draft.as_ref())
                    .is_some_and(|draft| draft.accepts_text()) =>
            {
                self.edit_key(event.code, submit);
            }
            _ if context == Context::Editor => self.cancel_pending_operator(),
            _ if key.modifiers.is_empty() && key.code == KeyCode::Esc => {
                if !self.edit_key(KeyCode::Esc, submit) {
                    if self.is_single_file() {
                        return true;
                    }
                    self.close();
                }
            }
            Some(Action::ComposeAgent)
                if self.agent.is_some() && matches!(self.screen(), Some(Screen::Outline(_))) =>
            {
                self.agent_draft = Some(crate::create::arguments::Arguments::text_field());
            }
            Some(Action::CreateChild) => self.start_create(),
            Some(Action::MoveSiblingDown) => self.move_adjacent(MoveDirection::After),
            Some(Action::MoveSiblingUp) => self.move_adjacent(MoveDirection::Before),
            Some(
                action @ (Action::AskAgent
                | Action::ShowActions
                | Action::SemanticRename
                | Action::Delete),
            ) => self.open_dialog(action),
            Some(Action::Edit) => {
                self.edit_key(KeyCode::Char('e'), submit);
            }
            Some(action @ (Action::Previous | Action::Next))
                if matches!(context, Context::Properties | Context::Inspector) =>
            {
                let key = if action == Action::Next {
                    KeyCode::Down
                } else {
                    KeyCode::Up
                };
                self.edit_key(key, submit);
            }
            Some(Action::Open) if self.focus == Focus::Explorer => {
                if self.settings_scope.is_some()
                    && self
                        .explorer
                        .selected_entry()
                        .is_some_and(|entry| !entry.directory)
                {
                    return true;
                }
                self.enter(load);
            }
            Some(action) => self.navigate(action, frame),
            None => {}
        }
        false
    }

    pub(super) fn set_focus(&mut self, target: Focus) {
        if self.focus == target
            || (!self.shows_project_explorer() && target == Focus::Explorer)
            || self.opened.is_none()
            || (target == Focus::Source && !matches!(self.screen(), Some(Screen::Outline(_))))
        {
            return;
        }
        self.cancel_pending_open();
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
                let previous = self.explorer.selected();
                self.explorer.navigate(action);
                if previous != self.explorer.selected() {
                    self.cancel_pending_open();
                }
            }
            return;
        }
        let Some(file) = self.opened.as_mut() else {
            return;
        };
        if paging
            && self.focus == Focus::Outline
            && let Screen::Unavailable {
                previous: Some(page),
                ..
            } = &mut file.screen
            && page.recovering_source_edit()
            && let Some(cursor) = &mut page.cursor
            && cursor.error.is_some()
        {
            scroll(&mut cursor.error_scroll, action, frame);
            return;
        }
        if paging
            && self.focus == Focus::Outline
            && !matches!(&file.screen, Screen::Outline(page) if page.cursor.is_some() || page.create.is_some())
            && let Some(failure) = self.refresh_failures.get_mut(&file.path)
        {
            scroll(&mut failure.scroll, action, frame);
            return;
        }
        let page = match &mut file.screen {
            Screen::Outline(page) => page,
            Screen::Unavailable { scroll: offset, .. } => {
                if paging {
                    scroll(offset, action, frame);
                }
                return;
            }
        };
        match action {
            Action::ToggleProperties if self.focus == Focus::Outline => {
                page.toggle_inline();
                return;
            }
            Action::ToggleProperties if self.focus == Focus::Source => {
                if page.cursor.as_ref().is_some_and(|c| c.draft.is_some()) {
                    self.set_focus(Focus::Outline);
                } else {
                    page.cursor = None;
                    page.tree.navigate(action);
                }
                return;
            }
            Action::ShowProperties
                if self.focus == Focus::Source
                    && page
                        .cursor
                        .as_ref()
                        .is_some_and(|c| c.list == PropertyList::Inline) =>
            {
                // Promote a suspended inline row, including its draft, to the full list.
                if let Some(mut cursor) = page.cursor.take() {
                    page.promote_inline_cursor(&mut cursor);
                    page.cursor = Some(cursor);
                }
                return;
            }
            Action::ShowProperties => {
                page.show_properties();
                return;
            }
            Action::ShowTag => {
                page.show_tag();
                return;
            }
            _ => {}
        }
        if let Some(cursor) = &mut page.cursor
            && cursor.pages_editor_feedback()
        {
            if paging {
                scroll(&mut cursor.error_scroll, action, frame);
                return;
            }
            if self.focus == Focus::Source {
                return;
            }
        }
        if paging
            && let Some(cursor) = &mut page.cursor
            && cursor.list == PropertyList::Modal
        {
            scroll(&mut cursor.value.scroll, action, frame);
            return;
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
            scroll(&mut page.scroll, action, frame);
            source::remember_top(page, frame.width);
        } else {
            let old = page.tree.selected;
            page.tree.navigate(action);
            if old != page.tree.selected {
                page.reset_reading();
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
            first_row: None,
            ..Paging::default()
        };
        self.handle_key(KeyEvent::from(key), &frame, load, |_, _, _| {
            Err(io::Error::other("no save callback in navigation test"))
        });
    }
}

fn scroll(offset: &mut usize, action: Action, frame: &Paging) {
    *offset = frame.first_row.unwrap_or(*offset);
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
    fn source_shortcuts_toggle_the_selected_node_and_return_to_the_same_pane() {
        use KeyCode::{Char, Down, Esc};
        use ardent_core::config::BrowserPreferences;
        let mut browser = Browser::new(files(None));
        let prefs = BrowserPreferences::from_yaml("schema: 1\nbrowser: {keymap: {navigation: {toggle_hints: F2}, source: {toggle_properties: v, show_properties: b, minimize_neighbor: z}}}").expect("test bindings");
        browser.keymap = keymap::Keymap::new(&prefs).expect("valid bindings");
        let load = |_: &str| editing_document("old");
        browser.enter(&load);
        browser.key(Down, 4, false, &load);
        browser.set_focus(Focus::Source);
        let press = |browser: &mut Browser, key| browser.key(key, 4, false, &load);
        press(&mut browser, KeyCode::F(2));
        let hints = render::snapshot(&browser, 110, 30).0.join("\n");
        assert!(hints.contains("v properties · b property list · z resize"));
        for open in [true, false] {
            press(&mut browser, Char('v'));
            let Some(Screen::Outline(page)) = browser.screen() else {
                unreachable!()
            };
            assert_eq!(page.tree.properties_open(page.tree.selected), open);
            assert_eq!(browser.context(), Context::Source);
        }
        for close in [Esc, Char('q')] {
            press(&mut browser, Char('b'));
            assert_eq!(browser.context(), Context::Inspector);
            assert!(
                render::snapshot(&browser, 110, 30)
                    .0
                    .join("\n")
                    .contains("passage properties")
            );
            press(&mut browser, close);
            assert_eq!(browser.context(), Context::Source);
        }
        press(&mut browser, Char('z'));
        assert_eq!(browser.minimized, Some(Focus::Outline));
        press(&mut browser, Char('z'));
        assert_eq!(browser.minimized, None);
        browser.set_focus(Focus::Outline);
        for key in [KeyCode::Tab, Down, Char('e'), Char('x')] {
            press(&mut browser, key);
        }
        browser.set_focus(Focus::Source);
        press(&mut browser, Char('b'));
        let cursor = browser.property_cursor().expect("resumed draft");
        assert!(cursor.list == PropertyList::Modal);
        assert_eq!(cursor.draft.as_ref().expect("inline draft").text, "oldx");
        press(&mut browser, Esc);
        press(&mut browser, Esc);
        assert_eq!(browser.context(), Context::Source);
    }

    #[test]
    fn q_closes_property_navigation_at_any_depth_then_quits_from_the_node() {
        use KeyCode::{Char, Down, Tab};
        let load = |_: &str| {
            let mut doc = editing_document("tomorrow")?;
            doc.declarations
                .insert((1, 0), "system.root.description".into());
            doc.declarations.insert((1, 1), "system.root.name".into());
            Ok(doc)
        };
        for start in [Tab, Char('p')] {
            for depth in [0, 1, 2] {
                let mut browser = Browser::new(files(None));
                browser.enter(&load);
                let press = |browser: &mut Browser, key| {
                    browser.handle_key(KeyEvent::from(key), &Paging::default(), &load, |_, _, _| {
                        Err(io::Error::other("unexpected save"))
                    })
                };
                press(&mut browser, Down);
                if start == Char('p') {
                    press(&mut browser, Tab);
                    press(&mut browser, KeyCode::Esc);
                }
                let before = render::snapshot(&browser, 70, 18).0;
                press(&mut browser, start);
                if start == Char('p') {
                    press(&mut browser, Down);
                }
                for _ in 0..depth {
                    press(&mut browser, Char('p'));
                }
                assert_eq!(
                    browser
                        .property_cursor()
                        .expect("property navigation")
                        .inspections
                        .len(),
                    depth
                );
                assert!(!press(&mut browser, Char('q')));
                assert_eq!(browser.context(), Context::Outline);
                if start == Tab {
                    press(&mut browser, Tab);
                }
                assert_eq!(render::snapshot(&browser, 70, 18).0, before);
                assert!(press(&mut browser, Char('q')));
            }
        }
    }

    #[test]
    fn editor_accepts_altgr_text_and_both_terminal_encodings_of_enter() {
        use crate::PropertyEditor;
        use KeyCode::{Char, Down, Enter};
        let load = |_: &str| editing_document("original");
        for preset in [PropertyEditor::Standard, PropertyEditor::Vim] {
            for save in [
                KeyEvent::from(Enter),
                KeyEvent::new(Char('m'), KeyModifiers::CONTROL),
            ] {
                let mut browser = Browser::new(files(None));
                browser.property_editor = preset;
                browser.enter(&load);
                for key in [Down, KeyCode::Tab, Down, Char('e')] {
                    browser.key(key, 4, false, &load);
                }
                if preset == PropertyEditor::Vim {
                    browser.key(Char('A'), 4, false, &load);
                }
                let altgr = KeyModifiers::ALT | KeyModifiers::CONTROL;
                browser.handle_key(
                    KeyEvent::new(Char('@'), altgr),
                    &Paging::default(),
                    &load,
                    |_, _, _| Err(io::Error::other("unexpected save")),
                );
                if preset == PropertyEditor::Vim && save.modifiers == KeyModifiers::CONTROL {
                    browser.key(KeyCode::Esc, 4, false, &load);
                }
                let mut submitted = None;
                browser.handle_key(save, &Paging::default(), &load, |_, text, _| {
                    submitted = Some(text.to_owned());
                    Err(io::Error::other("invalid value"))
                });
                assert_eq!(submitted.as_deref(), Some("original@"));
            }
        }
    }

    #[test]
    fn windows_shift_preserves_translated_text_and_vim_commands() {
        use KeyCode::{Char, Down, Enter};
        let load = |_: &str| editing_document("pay bill");
        use crate::PropertyEditor::{Standard, Vim};
        for (preset, chars, expected) in
            [(Standard, "aA", "pay billaA"), (Vim, "iaA", "pay aAbill")]
        {
            let mut browser = Browser::new(files(None));
            browser.property_editor = preset;
            browser.enter(&load);
            for key in [Down, KeyCode::Tab, Down, Char('e')] {
                browser.key(key, 4, false, &load);
            }
            if preset == Vim {
                browser.key(Char('w'), 4, false, &load);
            }
            for c in chars.chars() {
                let event = keymap::windows_text_event(KeyEvent::new(Char(c), KeyModifiers::SHIFT));
                browser.handle_key(event, &Paging::default(), &load, |_, _, _| {
                    Err(io::Error::other("unexpected save"))
                });
            }
            let mut submitted = None;
            browser.handle_key(Enter.into(), &Paging::default(), &load, |_, text, _| {
                submitted = Some(text.to_owned());
                Err(io::Error::other("test save"))
            });
            assert_eq!(submitted.as_deref(), Some(expected));
        }
    }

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
        for key in [
            Down,
            KeyCode::Tab,
            Char('j'),
            Char('e'),
            Char('i'),
            Char('X'),
        ] {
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
        for key in [
            Down,
            Char('m'),
            KeyCode::Tab,
            Char('j'),
            Char('e'),
            Char('d'),
        ] {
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
                .any(|row| row == "INSERT")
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
