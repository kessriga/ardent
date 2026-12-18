//! Inspect action groups and start a specific choice at the reviewed revision.

use crate::keymap::Action;
use ardent_core::actions::{
    ActionChoice, ActionId, ActionParameter, AvailableActions, SiblingPlacement,
    WorkspaceActionOffer,
};
use ardent_core::tags::ActionVerb;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Text;
use ratatui::widgets::Paragraph;

use super::display::review_text;
use crate::render::{self, Paging};

pub(super) struct ActionList {
    entries: Vec<Entry>,
    rejections: std::collections::BTreeMap<usize, String>,
    selected: usize,
}

#[derive(Clone)]
pub(super) enum Invocation {
    Create { parent: String, child_type: String },
    SetProperty { node: String, property: String },
    Delete,
    Move(SiblingPlacement),
    Workspace(WorkspaceActionOffer),
    Close,
}

struct Entry {
    depth: usize,
    label: String,
    description: Option<String>,
    expanded: Option<bool>,
    invocation: Option<Invocation>,
}

impl Entry {
    fn branch(depth: usize, label: String, invocation: Option<Invocation>) -> Self {
        Self {
            depth,
            label,
            description: None,
            expanded: Some(false),
            invocation,
        }
    }

    fn action(label: String, verb: ActionVerb, invocation: Option<Invocation>) -> Self {
        Self {
            description: Some(verb.description().into()),
            ..Self::branch(0, label, invocation)
        }
    }

    fn parameter(depth: usize, parameter: &ActionParameter, label: String) -> Vec<Self> {
        let mut row = Self::branch(depth, label, None);
        if let Some(description) = parameter.description.as_ref().filter(|s| !s.is_empty()) {
            let paragraphs = description.replace("\r\n", "\n");
            row.description = Some(
                paragraphs
                    .split('\n')
                    .map(review_text)
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
        let child = depth + 1;
        let mut rows = vec![
            row,
            Self::detail(child, format!("name: {}", parameter.name)),
            Self::detail(child, format!("required: {}", parameter.required)),
            Self::detail(child, format!("type: {}", parameter.value_type)),
        ];
        if let Some(constraint) = &parameter.constraint {
            rows.push(Self::detail(child, format!("constraint: {constraint}")));
        }
        if let Some(values) = &parameter.allowed_values {
            let items: Vec<_> = values
                .iter()
                .filter_map(|value| parameter.value_type.choice_kind().display(value))
                .collect();
            let label = format!(
                "allowed-values: {}",
                crate::render::list_label(items.iter())
            );
            if items.is_empty() {
                rows.push(Self::detail(child, label));
            } else {
                rows.push(Self::branch(child, label, None));
                rows.extend(
                    items
                        .into_iter()
                        .map(|value| Self::detail(child + 1, value)),
                );
            }
        }
        rows
    }

    fn detail(depth: usize, label: String) -> Self {
        Self {
            depth,
            label,
            description: None,
            expanded: None,
            invocation: None,
        }
    }
}

impl ActionList {
    #[cfg(test)]
    pub(super) fn from_offers(target: &str, actions: AvailableActions) -> Self {
        let snapshot = ardent_core::actions::InspectedActions {
            supported: actions,
            disabled: Default::default(),
        };
        let choices = snapshot.choices(target);
        Self::new(target, snapshot.supported, choices)
    }

    pub(super) fn new(
        target: &str,
        mut actions: AvailableActions,
        choices: Vec<ActionChoice>,
    ) -> Self {
        let mut entries = Vec::new();
        let mut rejections = std::collections::BTreeMap::new();
        for (verb, label) in [
            (ActionVerb::CreateNode, "create-node"),
            (ActionVerb::SetProperty, "set-property"),
        ] {
            let mut choices = choices
                .iter()
                .filter(|choice| choice.declaration.verb == verb)
                .peekable();
            if choices.peek().is_some() {
                entries.push(Entry::action(format!("@{label}"), verb, None));
            }
            let choices: Vec<_> = choices.collect();
            let keys: std::collections::BTreeSet<_> = choices
                .iter()
                .map(|c| c.declaration.target.as_str())
                .collect();
            let labels = ardent_core::tags::label_suffixes(keys.into_iter().map(|key| {
                let local = if verb == ActionVerb::SetProperty {
                    key.rsplit('.').next().unwrap_or(key)
                } else {
                    key
                };
                (key, local)
            }));
            for choice in choices {
                let branch = entries.len();
                Self::push_choice(
                    &mut entries,
                    target,
                    choice,
                    labels[choice.declaration.target.as_str()],
                );
                if verb == ActionVerb::CreateNode
                    && let Some(reason) = actions.rejected_creations.get(&choice.declaration.target)
                {
                    rejections.insert(branch, reason.clone());
                }
            }
        }
        for offer in actions.workspace {
            let enabled = offer.enabled && !offer.granted_by.is_empty();
            let mut label = format!("@{}", offer.id);
            if offer.id == ActionId::MoveNode {
                label.push_str(" into a new parent")
            }
            if offer.node_path != target {
                label.push_str(&format!(" on {}", offer.node_path));
            }
            if !enabled {
                label.push_str(" (disabled)");
            }
            entries.push(Entry::branch(
                0,
                label,
                enabled.then(|| Invocation::Workspace(offer.clone())),
            ));
            entries.push(Entry::detail(1, format!("target: {}", offer.node_path)));
            entries.push(Entry::detail(1, format!("result: {}", offer.result)));
            entries.push(Entry::detail(
                1,
                format!(
                    "granted-by: {}",
                    render::list_label(offer.granted_by.iter())
                ),
            ));
            for parameter in &offer.arguments {
                entries.extend(Entry::parameter(1, parameter, parameter.name.clone()));
            }
        }
        if !actions.moves.is_empty() {
            entries.push(Entry::action(
                "@move-node".into(),
                ActionVerb::MoveNode,
                None,
            ));
            for placement in std::mem::take(&mut actions.moves) {
                entries.push(Entry::branch(
                    1,
                    format!("{} {}", placement.direction.as_str(), placement.sibling),
                    Some(Invocation::Move(placement)),
                ));
            }
        }
        if let Some(path) = actions.delete {
            let invocation = if path == target {
                Invocation::Delete
            } else {
                Invocation::Close
            };
            entries.push(Entry::action(
                "@delete-node".into(),
                ActionVerb::DeleteNode,
                Some(invocation),
            ));
        }
        Self {
            entries,
            rejections,
            selected: 0,
        }
    }

    pub(super) fn add_refactorings(&mut self, titles: Vec<String>) {
        if titles.is_empty() {
            return;
        }
        self.entries
            .push(Entry::branch(0, "Refactorings".into(), None));
        self.entries
            .extend(titles.into_iter().map(|title| Entry::detail(1, title)));
    }

    fn push_choice(entries: &mut Vec<Entry>, target: &str, choice: &ActionChoice, label: &str) {
        let declaration = &choice.declaration;
        let key = &declaration.target;
        let mut label = label.to_owned();
        if choice.node_path != target {
            let relative = choice
                .node_path
                .strip_prefix(target)
                .filter(|suffix| suffix.starts_with(['/', '#']))
                .unwrap_or(&choice.node_path);
            label.push_str(" on ");
            label.push_str(relative);
        }
        let invocation = if !choice.enabled {
            label.push_str(" (disabled)");
            None
        } else if declaration.verb == ActionVerb::SetProperty {
            Some(Invocation::SetProperty {
                node: choice.node_path.clone(),
                property: key.clone(),
            })
        } else {
            Some(Invocation::Create {
                parent: choice.node_path.clone(),
                child_type: key.clone(),
            })
        };
        entries.push(Entry::branch(1, label, invocation));
        let mut arguments = choice.arguments.iter();
        let declaration_label = format!("declaration: {key}");
        if let Some(selector) = arguments.next() {
            entries.extend(Entry::parameter(2, selector, declaration_label));
        } else {
            entries.push(Entry::detail(2, declaration_label));
        }
        if !declaration.granted_by.is_empty() {
            entries.push(Entry::detail(
                2,
                format!(
                    "granted-by: {}",
                    crate::render::list_label(declaration.granted_by.iter())
                ),
            ));
        }
        entries.extend(arguments.flat_map(|arg| Entry::parameter(2, arg, arg.name.clone())));
    }

    fn visible_indices(&self) -> impl Iterator<Item = usize> + '_ {
        let mut hidden_below = usize::MAX;
        self.entries
            .iter()
            .enumerate()
            .filter_map(move |(index, row)| {
                if row.depth > hidden_below {
                    return None;
                }
                hidden_below = if row.expanded == Some(false) {
                    row.depth
                } else {
                    usize::MAX
                };
                Some(index)
            })
    }

    pub(super) fn selected_problem(&self) -> Option<&str> {
        self.rejections.get(&self.selected).map(String::as_str)
    }

    pub(super) fn selected_invocation(&self) -> Option<&Invocation> {
        match self.entries.get(self.selected) {
            Some(row) => row.invocation.as_ref(),
            None => Some(&Invocation::Close),
        }
    }

    pub(super) fn navigate(&mut self, action: Action) {
        let Some(row) = self.entries.get(self.selected) else {
            return;
        };
        let next = match action {
            Action::Previous => self
                .visible_indices()
                .take_while(|&i| i < self.selected)
                .last(),
            Action::Next => self.visible_indices().find(|&i| i > self.selected),
            Action::Unfold if row.expanded == Some(false) => {
                self.entries[self.selected].expanded = Some(true);
                None
            }
            Action::Unfold if row.expanded == Some(true) => {
                let child = self.selected + 1;
                self.entries
                    .get(child)
                    .filter(|r| r.depth > row.depth)
                    .map(|_| child)
            }
            Action::Fold if row.expanded == Some(true) => {
                self.entries[self.selected].expanded = Some(false);
                None
            }
            Action::Fold => self.entries[..self.selected]
                .iter()
                .rposition(|r| r.depth < row.depth),
            _ => None,
        };
        if let Some(next) = next {
            self.selected = next;
        }
    }

    pub(super) fn draw(&self, frame: &mut Frame<'_>, area: Rect, scroll: usize) -> Paging {
        let height = usize::from(area.height);
        if self.entries.is_empty() {
            let text = "No source actions available on this node.";
            let (lines, paging) =
                render::wrapped_page(text, usize::from(area.width), height, scroll);
            frame.render_widget(Paragraph::new(lines), area);
            return paging;
        }
        let visible: Vec<_> = self.visible_indices().collect();
        let branches = render::Branches::new(visible.iter().map(|&i| self.entries[i].depth));
        let selected = visible
            .iter()
            .position(|&i| i == self.selected)
            .unwrap_or(0);
        let width = usize::from(area.width.saturating_sub(2));
        let start = (selected + 1).saturating_sub(height);
        let mut selected_page = Paging::default();
        let items = visible
            .iter()
            .enumerate()
            .skip(start)
            .take(height)
            .map(|(index, &entry)| {
                let row = &self.entries[entry];
                let marker = match row.expanded {
                    Some(true) => '▾',
                    Some(false) => '▸',
                    None => '⚬',
                };
                let guides = branches.guides(index, width.saturating_sub(2));
                let width = width - guides.width;
                let label = format!("{marker} {}", review_text(&row.label));
                let offset = if index == selected { scroll } else { 0 };
                let (lines, paging) = match &row.description {
                    Some(description) if row.expanded == Some(true) => render::description_page(
                        &format!("{label}: {description}"),
                        width,
                        height,
                        offset,
                    ),
                    Some(description) => {
                        let preview = render::description_preview(&label, description, width);
                        return Text::from(guides.line(preview.into(), 0));
                    }
                    None if row.expanded == Some(false) => {
                        return Text::from(guides.line(render::ellipsize(&label, width).into(), 0));
                    }
                    None => render::wrapped_page(&label, width, height, offset),
                };
                let first = paging.first_row.unwrap_or(0);
                if index == selected {
                    selected_page = paging;
                }
                lines
                    .into_iter()
                    .enumerate()
                    .map(|(i, line)| guides.line(line, first + i))
                    .collect::<Text>()
            });
        render::selected_list(frame, area, items, selected.saturating_sub(start));
        selected_page
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::actions::{CreateSignature, PropertyAction};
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
    fn move_choices_keep_the_direction_and_exact_sibling() {
        let placement = SiblingPlacement {
            direction: ardent_core::actions::MoveDirection::Before,
            sibling: "notes.md#章/long-section-name/Install".into(),
        };
        let mut list = ActionList::from_offers(
            "notes.md#Usage",
            AvailableActions {
                moves: vec![placement.clone()],
                ..Default::default()
            },
        );
        list.navigate(Action::Unfold);
        list.navigate(Action::Next);
        assert!(
            matches!(list.selected_invocation(), Some(Invocation::Move(actual)) if *actual == placement)
        );
        assert!(
            view(&list, 80, 8, 0)
                .0
                .contains("/long-section-name/Install")
        );
        let compact = view(&list, 27, 8, 0).0;
        let row = compact
            .lines()
            .find(|line| line.contains("before notes.md#"))
            .expect("placement row");
        assert!(row.trim_end().ends_with('…'), "{compact}");
        assert!(!compact.contains("Install"));
        list.navigate(Action::Unfold);
        let full = view(&list, 27, 8, 0).0;
        assert!(full.contains("Install"), "{full}");
        assert!(
            matches!(list.selected_invocation(), Some(Invocation::Move(actual)) if *actual == placement)
        );
        list.navigate(Action::Fold);
        assert_eq!(view(&list, 27, 8, 0).0, compact);
    }

    #[test]
    fn deletion_shows_its_description_once_and_still_opens_confirmation() {
        let target = "engine.rs#fn reset";
        let mut list = ActionList::from_offers(
            target,
            AvailableActions {
                delete: Some(target.into()),
                ..Default::default()
            },
        );
        let (compact, _) = view(&list, 30, 4, 0);
        assert!(
            compact
                .lines()
                .next()
                .expect("action")
                .trim_end()
                .ends_with('…'),
            "{compact}"
        );
        assert_eq!(compact.lines().filter(|l| !l.trim().is_empty()).count(), 1);
        assert!(matches!(
            list.selected_invocation(),
            Some(Invocation::Delete)
        ));
        list.navigate(Action::Unfold);
        let rows = view(&list, 200, 4, 0).0;
        assert!(rows.contains("▾ @delete-node:"));
        assert_eq!(
            rows.matches(ActionVerb::DeleteNode.description()).count(),
            1
        );
        let (_, first) = view(&list, 30, 1, 0);
        assert!(first.more);
        let (last, last_page) = view(&list, 30, 1, usize::MAX);
        assert!(
            last.contains(
                ActionVerb::DeleteNode
                    .description()
                    .split_whitespace()
                    .last()
                    .expect("description")
            ),
            "{last}"
        );
        assert!(!last_page.more);
        list.navigate(Action::Fold);
        assert_eq!(view(&list, 30, 4, 0).0, compact);
        assert!(matches!(
            list.selected_invocation(),
            Some(Invocation::Delete)
        ));
    }

    #[test]
    fn parameter_descriptions_keep_project_text_readable_in_full() {
        let mut parameter = ActionParameter::required("value", None);
        parameter.description = Some(
            "Choose one.\r\n\r\nUse the values defined by the project. Preserve END\u{202e}".into(),
        );
        let mut entries = vec![Entry::branch(0, "action".into(), None)];
        entries.extend(Entry::parameter(1, &parameter, parameter.name.clone()));
        entries.push(Entry::detail(1, "next".into()));
        let mut list = ActionList {
            entries,
            selected: 0,
            rejections: Default::default(),
        };
        list.navigate(Action::Unfold);
        list.navigate(Action::Next);
        let (compact, _) = view(&list, 30, 2, 0);
        assert!(compact.contains("> ├─▸ value: Choose one.…"), "{compact}");
        list.navigate(Action::Unfold);
        let (first, page) = view(&list, 30, 2, 0);
        assert!(first.contains("> ├─▾ value: Choose one."), "{first}");
        assert_eq!(first.lines().nth(1).expect("blank paragraph").trim(), "│");
        let (next, _) = view(&list, 30, 2, page.page_height);
        assert!(
            next.contains("> │ Use the values defined") && !next.contains("├─"),
            "{next}"
        );
        assert!(page.more);
        let (last, page) = view(&list, 30, 2, usize::MAX);
        assert!(last.contains(r"END\u{202e}"), "{last}");
        assert!(!page.more);
    }

    #[test]
    fn folds_actions_and_shortens_only_descendant_targets() {
        let target = "engine.rs#fn reset";
        let actions = AvailableActions {
            node_path: target.into(),
            workspace: Vec::new(),
            moves: Vec::new(),
            blocked: Default::default(),
            rejected_creations: Default::default(),
            delete: None,

            revision: "r1".into(),
            create: vec![CreateSignature {
                requirements_revision: String::new(),
                child_type: "rust.fn".into(),
                properties: vec![],
                nodes: vec![],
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
        let mut snapshot = ardent_core::actions::InspectedActions {
            supported: actions,
            disabled: Default::default(),
        };
        snapshot.disabled.insert(
            target.into(),
            ["set-property rust.fn.visibility".into()].into(),
        );
        let choices = snapshot.choices(target);
        let mut list = ActionList::new(target, snapshot.supported, choices);
        list.navigate(Action::Previous);
        let (rows, _) = view(&list, 74, 9, 0);
        assert!(rows.contains("> ▸ @create-node:"));
        assert!(rows.contains("▸ @set-property:"));
        assert!(!rows.contains("rust.fn"));
        assert!(list.selected_invocation().is_none());
        list.navigate(Action::Unfold);
        list.navigate(Action::Unfold);
        assert!(
            matches!(list.selected_invocation(), Some(Invocation::Create { child_type, .. }) if child_type == "rust.fn")
        );
        list.navigate(Action::Unfold);
        let (rows, _) = view(&list, 74, 9, 0);
        assert!(!rows.contains("⚬ child-type"));
        assert!(rows.contains("declaration: rust.fn"));
        assert!(!rows.contains("⚬ name:"));
        list.navigate(Action::Next);
        list.navigate(Action::Unfold);
        let rows = view(&list, 100, 12, 0).0;
        assert!(rows.contains("⚬ name: child-type"));
        assert!(rows.contains("⚬ type: Tag"));
        list.navigate(Action::Fold);
        list.navigate(Action::Fold);
        for action in [
            Action::Fold,
            Action::Fold,
            Action::Fold,
            Action::Next,
            Action::Unfold,
            Action::Next,
        ] {
            list.navigate(action);
        }
        let (rows, _) = view(&list, 74, 9, 0);
        assert!(rows.contains("> ├─▸ visibility (disabled)"), "{rows}");
        assert!(list.selected_invocation().is_none());
        assert!(rows.contains("▸ visibility on /body/fn nested"));
        assert!(rows.contains("▸ visibility on engine.rs#fn resetting/body/fn nested"));
        list.navigate(Action::Next);
        assert!(
            matches!(list.selected_invocation(), Some(Invocation::SetProperty { node, property }) if node == "engine.rs#fn reset/body/fn nested" && property == "rust.fn.visibility")
        );
    }

    #[test]
    fn follows_selection_and_pages_long_arguments_in_a_short_viewport() {
        let target = "engine.rs";
        let actions = AvailableActions {
            node_path: target.into(),
            workspace: Vec::new(),
            moves: Vec::new(),
            blocked: Default::default(),
            rejected_creations: Default::default(),
            delete: None,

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
        let snapshot = ardent_core::actions::InspectedActions {
            supported: actions,
            disabled: Default::default(),
        };
        let mut choices = snapshot.choices(target);
        let argument = &mut choices.last_mut().expect("last field").arguments[1];
        argument.value_type = ardent_core::tags::ValueType::Boolean;
        argument.allowed_values = Some(vec![ardent_core::view::FieldValue::Flag(false)]);
        let mut list = ActionList::new(target, snapshot.supported, choices);
        list.navigate(Action::Unfold);
        for _ in 0..20 {
            list.navigate(Action::Next);
        }
        assert!(view(&list, 25, 3, 0).0.contains("> └─▸ field-19"));
        list.navigate(Action::Unfold);
        list.navigate(Action::Next);
        list.navigate(Action::Next);
        list.navigate(Action::Unfold);
        for _ in 0..4 {
            list.navigate(Action::Next);
        }
        let (first, page) = view(&list, 25, 3, 0);
        assert!(first.contains(">     ├─⚬ constraint:"), "{first}");
        assert_eq!(first.matches("├─").count(), 1);
        assert!(page.more);
        let (last, page) = view(&list, 25, 3, usize::MAX);
        assert!(
            last.lines().all(|line| line.contains("│ "))
                && last.replace(['\n', ' ', '│'], "").contains(r"END\u{202e}"),
            "{last}"
        );
        assert!(!page.more);
        assert!(view(&list, 70, 5, 30).0.contains(r"END\u{202e}"));
        list.navigate(Action::Next);
        list.navigate(Action::Unfold);
        list.navigate(Action::Next);
        let rows = view(&list, 70, 16, 0).0;
        assert!(rows.contains("⚬ type: Boolean"), "{rows}");
        assert!(rows.contains("▾ allowed-values"), "{rows}");
        assert!(rows.contains("⚬ false"), "{rows}");
    }
}
