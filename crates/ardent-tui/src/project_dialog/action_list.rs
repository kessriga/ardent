//! Action signatures for the selected outline node.

use std::collections::BTreeSet;

use crate::instance_actions::InspectorAction;
use crate::keymap::Action;
use ardent_core::actions::AvailableActions;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Text;
use ratatui::widgets::Paragraph;

use super::display::{self, review_text};
use crate::render::{self, Paging};

pub(super) struct ActionList {
    entries: Vec<Entry>,
    expanded: BTreeSet<usize>,
    selected: usize,
}

struct Entry {
    label: String,
    arguments: Vec<String>,
    delete: bool,
}

impl ActionList {
    pub(super) fn new(target: &str, actions: AvailableActions) -> Self {
        Self {
            entries: InspectorAction::explain(target, actions)
                .into_iter()
                .map(|action| Entry {
                    delete: action.key == "delete-node" && action.node_path == target,
                    label: action.label,
                    arguments: action
                        .signature
                        .lines()
                        .map(|line| line.into_owned())
                        .collect(),
                })
                .collect(),
            expanded: BTreeSet::new(),
            selected: 0,
        }
    }

    fn rows(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.entries.iter().enumerate().flat_map(|(index, entry)| {
            let last = if self.expanded.contains(&index) {
                entry.arguments.len()
            } else {
                0
            };
            (0..=last).map(move |field| (index, field))
        })
    }

    pub(super) fn delete_selected(&self) -> bool {
        self.rows()
            .nth(self.selected)
            .is_some_and(|(index, field)| field == 0 && self.entries[index].delete)
    }

    pub(super) fn navigate(&mut self, action: Action) {
        let row = self.rows().nth(self.selected);
        match (action, row) {
            (Action::Previous, _) => self.selected = self.selected.saturating_sub(1),
            (Action::Next, _) => {
                self.selected = (self.selected + 1).min(self.rows().count().saturating_sub(1));
            }
            (Action::Unfold, Some((index, 0))) => {
                if !self.expanded.insert(index) {
                    self.selected += 1;
                }
            }
            (Action::Fold, Some((index, 0))) => {
                self.expanded.remove(&index);
            }
            (Action::Fold, Some((_, field))) => self.selected -= field,
            _ => {}
        }
    }

    pub(super) fn draw(&self, frame: &mut Frame<'_>, area: Rect, scroll: usize) -> Paging {
        let height = usize::from(area.height);
        if self.entries.is_empty() {
            let text = "No source actions available on this node.";
            let (lines, paging) =
                display::wrapped_page(text, usize::from(area.width), height, scroll);
            frame.render_widget(Paragraph::new(lines), area);
            return paging;
        }
        let labels = self.rows().map(|(index, field)| {
            let entry = &self.entries[index];
            if field == 0 {
                let bullet = if self.expanded.contains(&index) {
                    '▾'
                } else {
                    '▸'
                };
                format!("{bullet} {}", review_text(&entry.label))
            } else {
                format!("  ⚬ {}", review_text(&entry.arguments[field - 1]))
            }
        });
        let width = usize::from(area.width.saturating_sub(2));
        let start = (self.selected + 1).saturating_sub(height);
        let mut selected_page = Paging::default();
        let items = labels
            .enumerate()
            .skip(start)
            .take(height)
            .map(|(index, label)| {
                let offset = if index == self.selected { scroll } else { 0 };
                let (lines, paging) = display::wrapped_page(&label, width, height, offset);
                if index == self.selected {
                    selected_page = paging;
                }
                Text::from(lines)
            });
        render::selected_list(frame, area, items, self.selected.saturating_sub(start));
        selected_page
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::actions::{
        ArgumentEditor, CreateArgument, CreateSignature, NodeAction, NodeActionOffer,
        PropertyAction,
    };
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn view(list: &ActionList, width: u16, height: u16, scroll: usize) -> (String, Paging) {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
        let mut page = Paging::default();
        terminal
            .draw(|frame| {
                page = list.draw(frame, frame.area(), scroll);
            })
            .expect("draw actions");
        let buffer = terminal.backend().buffer();
        let text = (0..height)
            .map(|row| {
                (0..width)
                    .map(|col| buffer[(col, row)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        (text, page)
    }

    #[test]
    fn folds_actions_and_shortens_only_descendant_targets() {
        let target = "engine.rs#fn reset";
        let actions = AvailableActions {
            delete: None,
            node_edits: Vec::new(),
            revision: "r1".into(),
            create: vec![CreateSignature {
                child_type: "rust.fn".into(),
                arguments: vec![CreateArgument {
                    name: "name".into(),
                    required: true,
                    constraint: Some("identifier".into()),
                }],
            }],
            set_property: [
                target,
                "engine.rs#fn reset/body/fn nested",
                "engine.rs#fn resetting/body/fn nested",
            ]
            .map(|path| PropertyAction {
                node_path: path.into(),
                declaration: "rust.fn.visibility".into(),
                property: "visibility".into(),
                constraint: String::new(),
            })
            .into(),
        };
        let mut list = ActionList::new(target, actions);
        list.navigate(Action::Previous);
        let (rows, _) = view(&list, 74, 9, 0);
        assert!(rows.contains("> ▸ create-node rust.fn"));
        assert!(rows.contains("▸ set-property visibility on /body/fn nested"));
        assert!(
            rows.contains("▸ set-property visibility on engine.rs#fn resetting/body/fn nested")
        );
        assert!(!rows.contains(" on engine.rs#fn reset "));
        assert!(!rows.contains("required text"));
        list.navigate(Action::Unfold);
        list.navigate(Action::Unfold);
        let (rows, _) = view(&list, 74, 9, 0);
        assert!(rows.contains(">   ⚬ child_type (required text): rust.fn"));
        assert!(rows.contains("⚬ name (required text): identifier"));
        list.navigate(Action::Fold);
        list.navigate(Action::Fold);
        list.navigate(Action::Next);
        let (rows, _) = view(&list, 74, 9, 0);
        assert!(rows.contains("> ▸ set-property visibility "));
        assert!(!rows.contains("required text"));
    }

    #[test]
    fn explains_the_live_node_edit_and_its_argument_editor() {
        let target = "example#block";
        let actions = AvailableActions {
            delete: None,
            revision: String::new(),
            create: Vec::new(),
            set_property: Vec::new(),
            node_edits: vec![NodeActionOffer {
                node_path: target.into(),
                action: NodeAction::SetContents,
                editor: ArgumentEditor::Multiline,
            }],
        };
        let mut list = ActionList::new(target, actions);
        list.navigate(Action::Unfold);
        let rows = view(&list, 50, 5, 0).0;
        assert!(rows.contains("▾ set-contents"));
        assert!(rows.contains("⚬ value (required text)"));
        assert!(rows.contains("⚬ editor: multiline"));
    }

    #[test]
    fn follows_selection_and_pages_long_arguments_in_a_short_viewport() {
        let target = "engine.rs";
        let actions = AvailableActions {
            delete: None,
            node_edits: Vec::new(),
            revision: String::new(),
            create: vec![],
            set_property: (0..20)
                .map(|index| PropertyAction {
                    node_path: target.into(),
                    declaration: format!("demo.field-{index}"),
                    property: format!("field-{index}"),
                    constraint: format!("{}END\u{202e}", "x".repeat(90)),
                })
                .collect(),
        };
        let mut list = ActionList::new(target, actions);
        for _ in 1..20 {
            list.navigate(Action::Next);
        }
        assert!(
            view(&list, 25, 3, 0)
                .0
                .contains("> ▸ set-property field-19")
        );
        list.navigate(Action::Unfold);
        list.navigate(Action::Next);
        list.navigate(Action::Next);
        let (first, page) = view(&list, 25, 3, 0);
        assert!(first.contains(">   ⚬ value"));
        assert!(page.more);
        let (last, page) = view(&list, 25, 3, page.page_height);
        assert!(last.contains(r"END\u{202e}"));
        assert!(!page.more);
        assert!(view(&list, 70, 5, 30).0.contains(r"END\u{202e}"));
    }
}
