//! Project the current document's failures into the outline without running actions.
use ardent_core::tags::local;
use std::collections::BTreeMap;

use crossterm::event::{KeyCode, KeyEvent};

use crate::keymap::Action;
use crate::text_viewer::TextViewer;
use crate::{Browser, Focus, Page, PropertyCursor, PropertyList, Screen, Tree};

#[derive(Clone, Copy, PartialEq)]
enum ErrorTarget {
    Node {
        node: usize,
        property: Option<usize>,
    },
    Project,
    Declaration,
}

#[derive(PartialEq)]
pub(super) struct ErrorRow {
    target: ErrorTarget,
    pub(super) text: String,
}

impl ErrorRow {
    fn node(&self) -> Option<usize> {
        match self.target {
            ErrorTarget::Node { node, .. } => Some(node),
            ErrorTarget::Project | ErrorTarget::Declaration => None,
        }
    }

    pub(super) fn is_property(&self) -> bool {
        matches!(
            self.target,
            ErrorTarget::Node {
                property: Some(_),
                ..
            }
        )
    }
}

pub(super) struct ErrorOutline {
    pub(super) rows: Vec<ErrorRow>,
    pub(super) tree: Tree,
}

impl ErrorOutline {
    pub(super) fn new(page: &Page, previous: Option<Self>) -> Option<Self> {
        if page.error_count() == 0 {
            return None;
        }
        let doc = &page.document;
        let mut rules = BTreeMap::new();
        for ((path, _), message) in &doc.invariant_failures {
            rules.entry(path).or_insert_with(Vec::new).push(message);
        }
        let mut rows = Vec::new();
        for (node, item) in doc.outline.nodes.iter().enumerate() {
            let mut fields = doc
                .property_errors
                .range((node, 0)..=(node, usize::MAX))
                .peekable();
            let failures = rules.remove(&item.path).unwrap_or_default();
            if fields.peek().is_none() && failures.is_empty() {
                continue;
            }
            let label = doc.node_label(node);
            let text = if label == item.path {
                item.path.clone()
            } else {
                format!("{label} · {}", item.path)
            };
            rows.push(ErrorRow {
                target: ErrorTarget::Node {
                    node,
                    property: None,
                },
                text,
            });
            for (&slot, error) in fields {
                let name = doc
                    .declarations
                    .get(&slot)
                    .map(|key| doc.declaration_for_row(key))
                    .or_else(|| page.properties(node).get(slot.1).map(|p| p.name.as_str()))
                    .unwrap_or("Property");
                rows.push(ErrorRow {
                    target: ErrorTarget::Node {
                        node,
                        property: Some(slot.1),
                    },
                    text: format!("{} · {error}", local::display(name)),
                });
            }
            for message in failures {
                let text = message
                    .strip_prefix(&item.path)
                    .and_then(|s| s.strip_prefix(": "))
                    .unwrap_or(message);
                rows.push(ErrorRow {
                    target: ErrorTarget::Node {
                        node,
                        property: None,
                    },
                    text: text.to_owned(),
                });
            }
        }
        if !doc.declaration_errors.is_empty() {
            rows.push(ErrorRow {
                target: ErrorTarget::Project,
                text: "Project declarations".into(),
            });
            rows.extend(doc.declaration_errors.iter().map(|message| ErrorRow {
                target: ErrorTarget::Declaration,
                text: message.clone(),
            }));
        }
        if let Some(old) = previous
            && old.rows == rows
        {
            return Some(old);
        }
        let tree = Tree::sections(rows.chunk_by(|a, b| a.node() == b.node()).map(<[_]>::len))?;
        Some(Self { rows, tree })
    }

    fn selected(&self) -> &ErrorRow {
        &self.rows[self.tree.selected]
    }
}

impl Page {
    pub(super) fn error_count(&self) -> usize {
        self.document.property_errors.len()
            + self.document.invariant_failures.len()
            + self.document.declaration_errors.len()
    }

    pub(super) fn source_node(&self) -> usize {
        self.errors
            .as_ref()
            .and_then(|errors| errors.selected().node())
            .unwrap_or(self.tree.selected)
    }

    fn inspect_error(&mut self, node: usize, property: Option<usize>) {
        let outline = &self.document.outline;
        let path = &outline.nodes[node].path;
        self.tree.show_hidden_target(outline, path);
        if !self.tree.reveal(outline, path) {
            return;
        }
        self.cursor = property.map(|property| {
            let mut cursor = PropertyCursor {
                list: PropertyList::Modal,
                ..Default::default()
            };
            self.select_node_property(&mut cursor, property);
            cursor
        });
        self.show_properties();
    }
}

impl Browser {
    pub(super) fn can_browse_errors(&self) -> bool {
        let Some(Screen::Outline(page)) = self.screen() else {
            return false;
        };
        self.bar.is_none()
            && self.command_menu.is_none()
            && self.property_command.is_none()
            && self.text_viewer.is_none()
            && self.dialog.as_ref().is_none_or(|dialog| dialog.minimized)
            && page.error_count() > 0
            && page.create.is_none()
            && page.tag_input.is_none()
            && page.cursor.as_ref().is_none_or(|cursor| {
                cursor.list == PropertyList::Inline
                    && cursor.draft.is_none()
                    && cursor.error.is_none()
                    && cursor.inspections.is_empty()
            })
    }

    pub(super) fn error_key(&mut self, key: KeyEvent, action: Option<Action>) -> bool {
        let toggle = action == Some(Action::BrowseErrors) && self.can_browse_errors();
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|f| &mut f.screen) else {
            return false;
        };
        let Some(errors) = &mut page.errors else {
            if !toggle {
                return false;
            }
            let Some(errors) = ErrorOutline::new(page, None) else {
                return false;
            };
            page.errors = Some(errors);
            page.reset_reading();
            self.set_focus(Focus::Outline);
            return true;
        };
        if !toggle && self.focus == Focus::Explorer {
            return false;
        }
        let plain = key.modifiers.is_empty();
        if toggle || plain && matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
            page.errors = None;
            page.reset_reading();
        } else if action == Some(Action::ShowProperties)
            || action.is_none() && plain && key.code == KeyCode::Enter
        {
            match errors.selected().target {
                ErrorTarget::Node { node, property } => {
                    page.errors = None;
                    page.inspect_error(node, property);
                    page.reset_reading();
                    self.set_focus(Focus::Outline);
                }
                ErrorTarget::Project => {
                    self.text_viewer = Some(TextViewer::new(
                        "Project declarations",
                        page.document
                            .declaration_errors
                            .iter()
                            .flat_map(|message| message.lines()),
                    ));
                }
                ErrorTarget::Declaration => {
                    self.text_viewer = Some(TextViewer::new(
                        "Project declaration",
                        errors.selected().text.lines(),
                    ));
                }
            }
        } else if self.focus == Focus::Source {
            return action == Some(Action::ToggleProperties);
        } else if let Some(action) = action {
            if matches!(
                action,
                Action::ToggleHints
                    | Action::MinimizeNeighbor
                    | Action::PageUp
                    | Action::PageDown
                    | Action::FocusSource
                    | Action::FocusExplorer
                    | Action::SwitchFocus
            ) {
                return false;
            }
            let before = errors.selected().node();
            errors.tree.navigate(action);
            if errors.selected().node() != before {
                page.reset_reading();
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        render,
        tests::{editing_document, files},
    };
    use ardent_core::tags::RequiredValueError;
    use std::io;

    fn invalid(_: &str) -> io::Result<crate::Document> {
        let mut doc = editing_document("invalid")?;
        doc.property_errors
            .insert((1, 1), RequiredValueError::Missing);
        doc.declarations
            .insert((1, 2), local::identity("0000000001", "deadline"));
        doc.property_errors.insert(
            (1, 2),
            RequiredValueError::Invalid("expected Integer".into()),
        );
        Ok(doc)
    }

    fn screen(browser: &Browser) -> String {
        render::snapshot(browser, 104, 24).0.join("\n")
    }

    #[test]
    fn count_matches_failure_rows_across_nodes_and_declarations() -> io::Result<()> {
        let mut doc = invalid("")?;
        doc.declaration_errors.push("Invalid score".into());
        doc.invariant_failures.insert(
            (doc.outline.nodes[1].path.clone(), "valid".into()),
            "Invalid state".into(),
        );
        let page = Page::new(doc)?;
        let errors = ErrorOutline::new(&page, None).expect("mixed failures");
        assert_eq!(page.error_count(), 4);
        assert_eq!(errors.rows.len(), page.error_count() + 2);
        Ok(())
    }

    #[test]
    fn project_errors_have_their_own_section_without_a_node_target() -> io::Result<()> {
        let mut doc = editing_document("true")?;
        doc.declaration_errors
            .push("#unused.valid: expected Boolean".into());
        let page = Page::new(doc)?;
        assert_eq!(page.error_count(), 1);
        let outline = ErrorOutline::new(&page, None).expect("declaration section");
        assert_eq!(outline.rows.len(), 2);
        assert_eq!(outline.rows[0].text, "Project declarations");
        assert!(outline.rows[1].node().is_none());
        assert!(outline.rows[1].text.contains("#unused.valid"));
        Ok(())
    }

    #[test]
    fn inspect_project_errors_wraps_the_reason_and_keeps_the_selection() {
        let load = |_: &str| {
            let mut doc = editing_document("true")?;
            doc.declaration_errors = vec![
                format!(
                    "#review.valid: {}\nexpected Boolean",
                    "bad expression ".repeat(5)
                ),
                "#other.valid: another error".into(),
            ];
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for code in [KeyCode::Char('E'), KeyCode::Enter] {
            browser.key(code, 10, false, &load);
        }
        let viewer = browser.text_viewer.as_ref().expect("project errors");
        assert!(viewer.text.contains("#review.valid") && viewer.text.contains("#other.valid"));
        for code in [KeyCode::Esc, KeyCode::Right, KeyCode::Down] {
            browser.key(code, 10, false, &load);
        }
        for code in [KeyCode::Enter, KeyCode::Char('p')] {
            browser.key(code, 10, false, &load);
            let viewer = browser.text_viewer.as_ref().expect("selected declaration");
            assert!(!viewer.text.contains("#other.valid"));
            let wrapped = render::snapshot(&browser, 60, 24).0.join("\n");
            assert!(wrapped.contains("expected Boolean"), "{wrapped}");
            browser.key(KeyCode::Esc, 10, false, &load);
            assert!(browser.text_viewer.is_none());
            assert!(screen(&browser).contains("#review.valid"));
        }
    }

    #[test]
    fn errors_unfold_in_the_outline_and_open_the_selected_property() -> io::Result<()> {
        let mut browser = Browser::new(files(None));
        browser.enter(&invalid);
        assert!(screen(&browser).ends_with("E: 2"));
        browser.key(KeyCode::Char('E'), 10, false, &invalid);
        let folded = screen(&browser);
        assert!(!folded.contains("+ notes.md"), "{folded}");
        assert!(
            matches!(browser.screen(), Some(Screen::Outline(page)) if page.source_node() == 1 && page.tree.selected == 0)
        );
        for part in ["Explorer", "Errors  notes.md", "+ passage", "Source"] {
            assert!(folded.contains(part), "{folded}");
        }
        assert!(!folded.contains("deadline"));
        browser.key(KeyCode::Right, 10, false, &invalid);
        let expanded = screen(&browser);
        assert!(
            expanded.contains("checked")
                && expanded.contains("self.deadline · expected Integer")
                && !expanded.contains("self:"),
            "{expanded}"
        );
        assert!(!expanded.contains("hidden"));
        for code in [KeyCode::Down, KeyCode::Char('j'), KeyCode::Enter] {
            browser.key(code, 10, false, &invalid);
        }
        let Some(Screen::Outline(page)) = browser.screen() else {
            return Err(io::Error::other("missing document"));
        };
        assert_eq!(page.tree.selected, 1);
        assert_eq!(
            page.selected_node_property(page.cursor.as_ref().expect("inspector")),
            Some((1, 2))
        );
        Ok(())
    }

    #[test]
    fn error_outline_respects_enter_bindings_in_navigation_and_hints() -> io::Result<()> {
        use crate::keymap::Keymap;
        use ardent_core::config::BrowserPreferences;

        let mut browser = Browser::new(files(None));
        browser.enter(&invalid);
        browser.show_key_hints = true;
        browser.key(KeyCode::Char('E'), 10, false, &invalid);
        assert!(screen(&browser).contains("Enter inspect"));

        let prefs = BrowserPreferences::from_yaml(
            "schema: 1\nbrowser: {keymap: {outline: {next: Enter, show_properties: v}}}",
        )
        .expect("preferences");
        browser.keymap = Keymap::new(&prefs).expect("keymap");
        let hints = screen(&browser);
        assert!(hints.contains("Enter/k move"), "{hints}");
        assert!(
            hints.contains("v inspect") && !hints.contains("Enter inspect"),
            "{hints}"
        );
        for key in [KeyCode::Right, KeyCode::Enter, KeyCode::Char('v')] {
            browser.key(key, 10, false, &invalid);
        }
        let Some(Screen::Outline(page)) = browser.screen() else {
            return Err(io::Error::other("missing document"));
        };
        assert_eq!(
            page.selected_node_property(page.cursor.as_ref().expect("inspector")),
            Some((1, 1))
        );
        Ok(())
    }

    #[test]
    fn source_hints_follow_the_error_outline_until_it_closes() {
        let mut browser = Browser::new(files(None));
        browser.enter(&invalid);
        browser.show_key_hints = true;
        browser.key(KeyCode::Char('E'), 10, false, &invalid);
        browser.set_focus(Focus::Source);
        let hints = screen(&browser);
        for label in ["p inspect", "E return", "Enter inspect", "q/Esc close"] {
            assert!(hints.contains(label), "{hints}");
        }
        for label in ["Tab properties", "p property list", "q quit"] {
            assert!(!hints.contains(label), "{hints}");
        }
        browser.key(KeyCode::Char('q'), 10, false, &invalid);
        let hints = screen(&browser);
        for label in ["Tab properties", "p property list", "q quit"] {
            assert!(hints.contains(label), "{hints}");
        }
    }

    #[test]
    fn errors_suspend_inline_selection_but_never_interrupt_a_draft() {
        let mut browser = Browser::new(files(None));
        browser.enter(&invalid);
        for key in [KeyCode::Down, KeyCode::Tab, KeyCode::Down] {
            browser.key(key, 10, false, &invalid);
        }
        for focus in [Focus::Source, Focus::Explorer] {
            browser.set_focus(focus);
            assert!(screen(&browser).contains("E: 2"));
            browser.key(KeyCode::Char('E'), 10, false, &invalid);
            assert!(screen(&browser).contains("Errors  notes.md"));
            assert!(browser.property_cursor().is_none());
            browser.key(KeyCode::Esc, 10, false, &invalid);
            assert_eq!(browser.property_cursor().expect("inline row").row, 1);
        }
        browser.key(KeyCode::Char('e'), 10, false, &invalid);
        assert!(browser.typing());
        for focus in [Focus::Source, Focus::Explorer] {
            browser.set_focus(focus);
            assert!(screen(&browser).contains("Errors: 2"));
            browser.key(KeyCode::Char('E'), 10, false, &invalid);
            assert!(!screen(&browser).contains("Errors  notes.md"));
        }
        browser.set_focus(Focus::Outline);
        assert!(browser.typing());
    }

    #[test]
    fn inspector_shows_the_selected_failure_even_when_messages_are_full() -> io::Result<()> {
        let load = |path: &str| {
            let mut doc = invalid(path)?;
            doc.declarations.insert((1, 2), "review.deadline".into());
            doc.diagnostics = vec!["Earlier failure".into(); 20];
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for code in [
            KeyCode::Char('E'),
            KeyCode::Right,
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Enter,
            KeyCode::Down,
        ] {
            browser.key(code, 10, false, &load);
        }
        let rendered = screen(&browser);
        assert!(
            rendered.contains("deadline properties") && rendered.contains("expected Integer"),
            "{rendered}"
        );
        browser.refresh(files(None), &|path| {
            let mut doc = load(path)?;
            doc.property_errors.clear();
            Ok(doc)
        });
        assert!(!screen(&browser).contains("expected Integer"));
        Ok(())
    }

    #[test]
    fn error_outline_scrolls_to_the_selected_row() {
        let load = |_: &str| {
            let mut doc = editing_document("invalid")?;
            for i in 0..30 {
                doc.invariant_failures.insert(
                    ("notes.md".into(), format!("rule{i:02}")),
                    format!("Failure {i:02}"),
                );
            }
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(KeyCode::Char('E'), 10, false, &load);
        browser.key(KeyCode::Right, 10, false, &load);
        let first = screen(&browser);
        assert!(
            first.contains("Failure 00") && !first.contains("Failure 29"),
            "{first}"
        );
        for _ in 0..30 {
            browser.key(KeyCode::Down, 10, false, &load);
        }
        let last = screen(&browser);
        assert!(!last.contains("Failure 00"), "{last}");
        assert!(
            last.lines()
                .any(|line| line.contains("> ") && line.contains("Failure 29")),
            "{last}"
        );
    }

    #[test]
    fn nodes_group_properties_and_rules_in_outline_order_until_repaired() -> io::Result<()> {
        let load = |path: &str| {
            let mut doc = invalid(path)?;
            for node in &doc.outline.nodes {
                doc.invariant_failures.insert(
                    (node.path.clone(), "valid".into()),
                    format!("{}: #task.valid: Invalid {}", node.path, node.label),
                );
            }
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(KeyCode::Char('h'), 10, false, &load);
        browser.key(KeyCode::Char('E'), 10, false, &load);
        let folded = screen(&browser);
        assert!(
            folded.contains("E: 4")
                && folded.contains("+ notes.md")
                && folded.matches("+ passage").count() == 1,
            "{folded}"
        );
        browser.key(KeyCode::Char(' '), 10, false, &load);
        assert!(screen(&browser).contains("Invalid notes.md"));
        browser.key(KeyCode::Char(']'), 10, false, &load);
        browser.key(KeyCode::Char('l'), 10, false, &load);
        let expanded = screen(&browser);
        assert!(
            expanded.contains("Invalid passage") && expanded.contains("deadline"),
            "{expanded}"
        );
        browser.refresh(files(None), &load);
        assert!(screen(&browser).contains("deadline"));
        browser.key(KeyCode::Char('h'), 10, false, &load);
        assert!(!screen(&browser).contains("deadline"));
        browser.key(KeyCode::Esc, 10, false, &load);
        let restored = screen(&browser);
        assert!(
            restored.contains("Outline  notes.md") && !restored.contains("passage"),
            "{restored}"
        );
        browser.set_focus(Focus::Explorer);
        browser.key(KeyCode::Char('E'), 10, false, &load);
        assert_eq!(browser.focus, Focus::Outline);
        assert!(screen(&browser).contains("Errors  notes.md"));
        browser.key(KeyCode::Char('E'), 10, false, &load);
        assert!(screen(&browser).contains("Outline  notes.md"));
        browser.set_focus(Focus::Source);
        browser.key(KeyCode::Char('E'), 10, false, &load);
        assert_eq!(browser.focus, Focus::Outline);
        assert!(screen(&browser).contains("Errors  notes.md"));
        browser.refresh(files(None), &|_| editing_document("repaired"));
        assert!(!screen(&browser).contains("Errors  notes.md"));
        assert!(!screen(&browser).contains("E: 4"));
        Ok(())
    }
}
