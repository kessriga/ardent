//! Read-only action signatures for the selected outline node.

use crate::keymap::Action;
use ardent_core::actions::AvailableActions;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Text;
use ratatui::widgets::Paragraph;

use super::display::{self, review_text};
use crate::render::{self, Paging};

struct Entry {
    label: String,
    arguments: Vec<String>,
    expanded: bool,
}

pub(super) struct ActionList {
    entries: Vec<Entry>,
    selected: usize,
}

fn action_label(mut label: String, target: &str, path: &str) -> String {
    if path != target {
        let path = path
            .strip_prefix(target)
            .filter(|suffix| suffix.starts_with(['/', '#']))
            .unwrap_or(path);
        label.push_str(" on ");
        label.push_str(path);
    }
    label
}

impl ActionList {
    pub(super) fn new(target: &str, actions: AvailableActions) -> Self {
        let mut entries = Vec::new();
        for action in actions.create {
            let mut arguments = vec![format!("child_type (required text): {}", action.child_type)];
            for arg in action.arguments {
                let required = if arg.required { "required" } else { "optional" };
                let constraint = arg.constraint.map(|c| format!(": {c}")).unwrap_or_default();
                arguments.push(format!("{} ({required} text){constraint}", arg.name));
            }
            entries.push(Entry {
                label: format!("create {}", action.child_type),
                arguments,
                expanded: false,
            });
        }
        for action in actions.set {
            entries.push(Entry {
                label: action_label(
                    format!("set {}", action.property),
                    target,
                    &action.node_path,
                ),
                arguments: vec![
                    format!("property (required text): {}", action.property),
                    format!("value (required text): {}", action.constraint),
                ],
                expanded: false,
            });
        }
        for action in actions.node_edits {
            entries.push(Entry {
                label: action_label(action.action.as_str().into(), target, &action.node_path),
                arguments: vec![
                    "value (required text)".into(),
                    format!("editor: {}", action.editor.as_str()),
                ],
                expanded: false,
            });
        }
        Self {
            selected: 0,
            entries,
        }
    }

    fn rows(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.entries.iter().enumerate().flat_map(|(index, entry)| {
            let last = if entry.expanded {
                entry.arguments.len()
            } else {
                0
            };
            (0..=last).map(move |field| (index, field))
        })
    }

    pub(super) fn navigate(&mut self, action: Action) {
        let row = self.rows().nth(self.selected);
        match (action, row) {
            (Action::Previous, _) => self.selected = self.selected.saturating_sub(1),
            (Action::Next, _) => {
                self.selected = (self.selected + 1).min(self.rows().count().saturating_sub(1));
            }
            (Action::Unfold, Some((index, 0))) => {
                if self.entries[index].expanded {
                    self.selected += 1;
                } else {
                    self.entries[index].expanded = true;
                }
            }
            (Action::Fold, Some((index, 0))) => {
                self.entries[index].expanded = false;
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
                let bullet = if entry.expanded { '▾' } else { '▸' };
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
            set: [
                target,
                "engine.rs#fn reset/body/fn nested",
                "engine.rs#fn resetting/body/fn nested",
            ]
            .map(|path| PropertyAction {
                node_path: path.into(),
                property: "visibility".into(),
                constraint: String::new(),
            })
            .into(),
        };
        let mut list = ActionList::new(target, actions);
        list.navigate(Action::Previous);
        let (rows, _) = view(&list, 74, 9, 0);
        assert!(rows.contains("> ▸ create rust.fn"));
        assert!(rows.contains("▸ set visibility on /body/fn nested"));
        assert!(rows.contains("▸ set visibility on engine.rs#fn resetting/body/fn nested"));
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
        assert!(rows.contains("> ▸ set visibility "));
        assert!(!rows.contains("required text"));
    }

    #[test]
    fn explains_the_live_node_edit_and_its_argument_editor() {
        let target = "example#block";
        let actions = AvailableActions {
            revision: String::new(),
            create: Vec::new(),
            set: Vec::new(),
            node_edits: vec![NodeActionOffer {
                node_path: target.into(),
                action: NodeAction::EditContents,
                editor: ArgumentEditor::Multiline,
            }],
        };
        let mut list = ActionList::new(target, actions);
        list.navigate(Action::Unfold);
        let rows = view(&list, 50, 5, 0).0;
        assert!(rows.contains("▾ edit-contents"));
        assert!(rows.contains("⚬ value (required text)"));
        assert!(rows.contains("⚬ editor: multiline"));
    }

    #[test]
    fn follows_selection_and_pages_long_arguments_in_a_short_viewport() {
        let target = "engine.rs";
        let actions = AvailableActions {
            node_edits: Vec::new(),
            revision: String::new(),
            create: vec![],
            set: (0..20)
                .map(|index| PropertyAction {
                    node_path: target.into(),
                    property: format!("field-{index}"),
                    constraint: format!("{}END\u{202e}", "x".repeat(90)),
                })
                .collect(),
        };
        let mut list = ActionList::new(target, actions);
        for _ in 1..20 {
            list.navigate(Action::Next);
        }
        assert!(view(&list, 25, 3, 0).0.contains("> ▸ set field-19"));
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
