//! Read-only action signatures for the selected outline node.

use ardent_core::actions::AvailableActions;
use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Text};
use ratatui::widgets::Paragraph;

use super::display::review_text;
use crate::render::{self, Paging};

struct Entry {
    label: String,
    arguments: Vec<String>,
    expanded: bool,
}

pub(super) struct ActionList {
    entries: Vec<Entry>,
    // Row zero is the target. Each expanded action adds its arguments to the visible rows.
    selected: usize,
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
            let mut label = format!("set {}", action.property);
            if action.node_path != target {
                let path = action
                    .node_path
                    .strip_prefix(target)
                    .filter(|suffix| suffix.starts_with(['/', '#']))
                    .unwrap_or(&action.node_path);
                label.push_str(" on ");
                label.push_str(path);
            }
            entries.push(Entry {
                label,
                arguments: vec![
                    format!("property (required text): {}", action.property),
                    format!("value (required text): {}", action.constraint),
                ],
                expanded: false,
            });
        }
        Self {
            selected: usize::from(!entries.is_empty()),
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

    pub(super) fn navigate(&mut self, key: KeyCode) {
        let row = self
            .selected
            .checked_sub(1)
            .and_then(|i| self.rows().nth(i));
        match (key, row) {
            (KeyCode::Up | KeyCode::Char('k'), _) => {
                self.selected = self.selected.saturating_sub(1)
            }
            (KeyCode::Down | KeyCode::Char('j'), _) => {
                self.selected = (self.selected + 1).min(self.rows().count());
            }
            (KeyCode::Right | KeyCode::Char('l'), Some((index, 0))) => {
                if self.entries[index].expanded {
                    self.selected += 1;
                } else {
                    self.entries[index].expanded = true;
                }
            }
            (KeyCode::Left | KeyCode::Char('h'), Some((index, 0))) => {
                self.entries[index].expanded = false;
            }
            (KeyCode::Left | KeyCode::Char('h'), Some((_, field))) => self.selected -= field,
            _ => {}
        }
    }

    pub(super) fn draw(
        &self,
        frame: &mut Frame<'_>,
        area: Rect,
        target: &str,
        scroll: usize,
    ) -> Paging {
        let target = format!("Target: {}", review_text(target));
        let height = usize::from(area.height);
        if self.entries.is_empty() {
            let text = format!("{target}\nNo source actions available on this node.");
            let (lines, paging) = wrapped_page(&text, usize::from(area.width), height, scroll);
            frame.render_widget(Paragraph::new(lines), area);
            return paging;
        }
        let labels = std::iter::once(target).chain(self.rows().map(|(index, field)| {
            let entry = &self.entries[index];
            if field == 0 {
                let bullet = if entry.expanded { '▾' } else { '▸' };
                format!("{bullet} {}", review_text(&entry.label))
            } else {
                format!("  ⚬ {}", review_text(&entry.arguments[field - 1]))
            }
        }));
        let width = usize::from(area.width.saturating_sub(2));
        let start = (self.selected + 1).saturating_sub(height);
        let mut selected_page = Paging::default();
        let items = labels
            .enumerate()
            .skip(start)
            .take(height)
            .map(|(index, label)| {
                let offset = if index == self.selected { scroll } else { 0 };
                let (lines, paging) = wrapped_page(&label, width, height, offset);
                if index == self.selected {
                    selected_page = paging;
                }
                Text::from(lines)
            });
        render::selected_list(frame, area, items, self.selected.saturating_sub(start));
        selected_page
    }
}

fn wrapped_page(
    text: &str,
    width: usize,
    height: usize,
    scroll: usize,
) -> (Vec<Line<'static>>, Paging) {
    let mut first_row = scroll;
    let mut lines = render::wrapped(text, width).skip(first_row).peekable();
    // A resize can put the old page beyond the end of the text.
    if first_row > 0 && lines.peek().is_none() {
        first_row = render::wrapped(text, width).count().saturating_sub(height);
        lines = render::wrapped(text, width).skip(first_row).peekable();
    }
    let visible = lines.by_ref().take(height).map(Line::from).collect();
    let paging = Paging {
        page_height: height,
        width,
        first_row: Some(first_row),
        more: lines.next().is_some(),
    };
    (visible, paging)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::actions::{CreateArgument, CreateSignature, PropertyAction};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn view(
        list: &ActionList,
        target: &str,
        width: u16,
        height: u16,
        scroll: usize,
    ) -> (String, Paging) {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
        let mut page = Paging::default();
        terminal
            .draw(|frame| {
                page = list.draw(frame, frame.area(), target, scroll);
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
                "engine.rs#fn reset/return",
                "engine.rs#fn resetting/return",
            ]
            .map(|path| PropertyAction {
                node_path: path.into(),
                property: "visibility".into(),
                constraint: String::new(),
            })
            .into(),
        };
        let mut list = ActionList::new(target, actions);
        let (rows, _) = view(&list, target, 74, 9, 0);
        assert!(rows.contains("> ▸ create rust.fn"));
        assert!(rows.contains("▸ set visibility on /return"));
        assert!(rows.contains("▸ set visibility on engine.rs#fn resetting/return"));
        assert!(!rows.contains(" on engine.rs#fn reset "));
        assert!(!rows.contains("required text"));
        list.navigate(KeyCode::Right);
        list.navigate(KeyCode::Char('l'));
        let (rows, _) = view(&list, target, 74, 9, 0);
        assert!(rows.contains(">   ⚬ child_type (required text): rust.fn"));
        assert!(rows.contains("⚬ name (required text): identifier"));
        list.navigate(KeyCode::Char('h'));
        list.navigate(KeyCode::Left);
        list.navigate(KeyCode::Down);
        let (rows, _) = view(&list, target, 74, 9, 0);
        assert!(rows.contains("> ▸ set visibility "));
        assert!(!rows.contains("required text"));
    }

    #[test]
    fn follows_selection_and_pages_long_arguments_in_a_short_viewport() {
        let target = "engine.rs";
        let actions = AvailableActions {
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
            list.navigate(KeyCode::Char('j'));
        }
        assert!(view(&list, target, 25, 3, 0).0.contains("> ▸ set field-19"));
        list.navigate(KeyCode::Right);
        list.navigate(KeyCode::Down);
        list.navigate(KeyCode::Down);
        let (first, page) = view(&list, target, 25, 3, 0);
        assert!(first.contains(">   ⚬ value"));
        assert!(page.more);
        let (last, page) = view(&list, target, 25, 3, page.page_height);
        assert!(last.contains(r"END\u{202e}"));
        assert!(!page.more);
        assert!(view(&list, target, 70, 5, 30).0.contains(r"END\u{202e}"));
    }
}
