use std::collections::BTreeSet;

use ardent_core::actions::{ReviewedMove, ReviewedReplacement};
use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Text};

use super::review_text;
use crate::keymap::{Action, Context, Keymap};
use crate::render::{self, PROPERTY_MARKER, Paging};
use crate::replacement_review;
use crate::text_viewer::TextViewer;

/// A validated operation and the arguments the reader can inspect before approval.
#[derive(Debug)]
pub struct PlanStep {
    pub summary: String,
    pub reason: String,
    pub details: Vec<String>,
    /// When present, the argument rows initialize this child type.
    pub initialized_type: Option<String>,
    pub replaces_contents: bool,
    pub replacements: Vec<ReviewedReplacement>,
    pub moves: Vec<ReviewedMove>,
    /// Field labels paired with the original values in execution order.
    pub arguments: Vec<(String, String)>,
}

/// Use a distinct confirmation key when either spelling of Y is a configured command.
pub(super) struct DecisionKeys {
    accept: Option<KeyCode>,
    reject: KeyCode,
}

impl DecisionKeys {
    pub(super) fn new(keymap: &Keymap) -> Self {
        let free = |key: KeyCode| keymap.resolve(Context::Properties, key.into()).is_none();
        let accept = if free(KeyCode::Char('y')) && free(KeyCode::Char('Y')) {
            Some(KeyCode::Char('Y'))
        } else {
            (1..=24)
                .map(KeyCode::F)
                .chain(['Y', 'y', '!'].map(KeyCode::Char))
                .find(|&key| free(key))
        };
        let reject = if free(KeyCode::Char('n')) && free(KeyCode::Char('N')) {
            KeyCode::Char('N')
        } else {
            KeyCode::Esc
        };
        Self { accept, reject }
    }

    pub(super) fn choices(&self) -> Option<String> {
        Some(format!("{}/{}", self.accept?, self.reject))
    }

    pub(super) fn accepts(&self, key: KeyCode) -> bool {
        self.accept == Some(key)
            || (key == KeyCode::Char('y') && self.accept == Some(KeyCode::Char('Y')))
    }

    pub(super) fn rejects(&self, key: KeyCode) -> bool {
        self.reject == key || (key == KeyCode::Char('n') && self.reject == KeyCode::Char('N'))
    }
}

// Variant order matches the order of the selectable rows.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Step,
    Detail(usize),
    Reason,
    Initializer,
    Value(usize),
    Change(usize),
}

type Node = (usize, Part);

struct ReviewedStep {
    plan: PlanStep,
    changes: Vec<replacement_review::Row>,
}

impl ReviewedStep {
    fn parent(&self, part: Part) -> Option<Part> {
        match part {
            Part::Step => None,
            Part::Value(_) if self.plan.initialized_type.is_some() => Some(Part::Initializer),
            Part::Change(index) => Some(
                self.changes[index]
                    .parent()
                    .map_or(Part::Step, Part::Change),
            ),
            _ => Some(Part::Step),
        }
    }
}

pub(crate) struct PlanOutline {
    steps: Vec<ReviewedStep>,
    open: BTreeSet<Node>,
    selected: Node,
}

#[derive(Default)]
struct Rows {
    lines: Vec<String>,
    positions: Vec<Position>,
}

struct Position {
    node: Node,
    line: usize,
    depth: usize,
}

impl Rows {
    fn start(&mut self, node: Node, depth: usize, width: usize) -> usize {
        self.positions.push(Position {
            node,
            line: self.lines.len(),
            depth,
        });
        width - (2 * depth).min(width.saturating_sub(2))
    }

    fn header(&mut self, node: Node, depth: usize, label: &str, width: usize) {
        let width = self.start(node, depth, width);
        self.lines.push(render::ellipsize(label, width));
    }

    fn text(&mut self, node: Node, depth: usize, text: &str, width: usize) {
        let width = self.start(node, depth, width);
        self.lines
            .extend(render::wrapped(&review_text(text), width.max(1)));
    }

    fn visible(
        self,
        first: usize,
        end: usize,
        width: usize,
        selected: Node,
    ) -> (Vec<Text<'static>>, Option<usize>) {
        let branches = render::Branches::new(self.positions.iter().map(|pos| pos.depth));
        let mut lines = self.lines.into_iter().skip(first);
        let mut items = Vec::new();
        let mut cursor = None;
        let start = self
            .positions
            .partition_point(|pos| pos.line <= first)
            .saturating_sub(1);
        for (index, pos) in self.positions.iter().enumerate().skip(start) {
            if pos.line >= end {
                break;
            }
            if pos.node == selected {
                cursor = Some(items.len());
            }
            let stop = self
                .positions
                .get(index + 1)
                .map_or(end, |next| next.line.min(end));
            let guides = branches.guides(index, width.saturating_sub(2));
            let visible = pos.line.max(first)..stop;
            items.push(
                visible
                    .zip(&mut lines)
                    .map(|(i, line)| guides.line(Line::raw(line), i - pos.line))
                    .collect(),
            );
        }
        (items, cursor)
    }
}

fn preview_lines(value: &str) -> Vec<&str> {
    let blank = |line: &&str| line.trim_matches([' ', '\t']).is_empty();
    let mut lines: Vec<_> = value.lines().skip_while(blank).collect();
    while lines.last().is_some_and(blank) {
        lines.pop();
    }
    lines
}

fn line_count(lines: usize) -> String {
    format!("({lines} {})", if lines == 1 { "line" } else { "lines" })
}

impl PlanOutline {
    pub(crate) fn new(steps: Vec<PlanStep>) -> Self {
        let steps = steps
            .into_iter()
            .map(|plan| {
                let changes = replacement_review::rows(&plan.replacements, &plan.moves);
                ReviewedStep { plan, changes }
            })
            .collect();
        Self {
            steps,
            open: BTreeSet::new(),
            selected: (0, Part::Step),
        }
    }

    pub(super) fn transcript(&self) -> String {
        let mut lines = Vec::new();
        for reviewed in &self.steps {
            let step = &reviewed.plan;
            lines.push(step.summary.clone());
            lines.extend(step.details.iter().cloned());
            lines.push(format!("reason: {}", step.reason));
            if let Some(kind) = &step.initialized_type {
                lines.push(format!("argument: {kind:?}"));
            }
            lines.extend(
                step.arguments
                    .iter()
                    .map(|(label, value)| format!("{label}: {value}")),
            );
            lines.extend(
                reviewed
                    .changes
                    .iter()
                    .map(replacement_review::Row::plain_text),
            );
        }
        lines.join("\n")
    }

    fn marker(&self, node: Node) -> char {
        if self.open.contains(&node) {
            '▾'
        } else {
            '▸'
        }
    }

    fn rows(&self, width: usize) -> Rows {
        let mut rows = Rows::default();
        for (index, reviewed) in self.steps.iter().enumerate() {
            let step = &reviewed.plan;
            let node = (index, Part::Step);
            let mut label = format!(
                "{} {} {}",
                self.marker(node),
                index + 1,
                review_text(&step.summary)
            );
            if !self.open.contains(&node) {
                if let [(_, value)] = step.arguments.as_slice()
                    && (step.replaces_contents || value.contains('\n'))
                {
                    let suffix = format!(" {}", line_count(preview_lines(value).len()));
                    label = render::ellipsize(&label, width.saturating_sub(suffix.len())) + &suffix;
                }
                rows.header(node, 0, &label, width);
                continue;
            }
            rows.header(node, 0, &label, width);
            for (i, detail) in step.details.iter().enumerate() {
                rows.text(
                    (index, Part::Detail(i)),
                    1,
                    &format!("{PROPERTY_MARKER} {detail}"),
                    width,
                );
            }
            let reason = if step.reason.contains('\n') {
                line_count(step.reason.lines().count())
            } else {
                review_text(&step.reason)
            };
            rows.header(
                (index, Part::Reason),
                1,
                &format!("{PROPERTY_MARKER} reason: {reason}"),
                width,
            );
            let fields_visible = if let Some(kind) = &step.initialized_type {
                let group = (index, Part::Initializer);
                let header = format!("{} argument: {kind:?}", self.marker(group));
                rows.text(group, 1, &header, width);
                self.open.contains(&group)
            } else {
                true
            };
            if fields_visible {
                for (i, (label, value)) in step.arguments.iter().enumerate() {
                    self.argument_rows(&mut rows, (index, Part::Value(i)), label, value, width);
                }
            }
            self.change_rows(&mut rows, index, width);
            if step.arguments.is_empty() && step.details.is_empty() && reviewed.changes.is_empty() {
                rows.lines.extend(
                    render::wrapped(&review_text(&step.summary), width.saturating_sub(4).max(1))
                        .map(|line| format!("  {line}")),
                );
            }
        }
        rows
    }

    fn change_rows(&self, rows: &mut Rows, index: usize, width: usize) {
        let mut folded_depth = None;
        for (i, change) in self.steps[index].changes.iter().enumerate() {
            let depth = change.depth();
            if folded_depth.is_some_and(|folded| folded < depth) {
                continue;
            }
            let node = (index, Part::Change(i));
            let folded = change.is_group() && !self.open.contains(&node);
            folded_depth = folded.then_some(depth);
            let marker = if change.is_group() {
                self.marker(node)
            } else {
                PROPERTY_MARKER
            };
            rows.text(
                node,
                depth + 1,
                &format!("{marker} {}", change.label),
                width,
            );
        }
    }

    fn argument_rows(&self, rows: &mut Rows, node: Node, label: &str, value: &str, width: usize) {
        let step = &self.steps[node.0].plan;
        let depth = 1 + usize::from(step.initialized_type.is_some());
        if !step.replaces_contents && !value.contains('\n') {
            rows.text(
                node,
                depth,
                &format!("{PROPERTY_MARKER} {label}: {value:?}"),
                width,
            );
            return;
        }
        let header = format!(
            "{PROPERTY_MARKER} {} {}",
            review_text(label),
            line_count(preview_lines(value).len())
        );
        rows.text(node, depth, &header, width);
    }

    pub(super) fn selected_text(&self) -> Option<(&str, &str)> {
        let (idx, part) = self.selected;
        let step = &self.steps[idx].plan;
        match part {
            Part::Reason => Some(("reason", &step.reason)),
            Part::Value(i) => {
                let (label, value) = step.arguments.get(i)?;
                (step.replaces_contents || value.contains('\n')).then_some((label, value))
            }
            _ => None,
        }
    }

    pub(super) fn viewer(&self) -> Option<TextViewer> {
        let (label, value) = self.selected_text()?;
        let title = if matches!(self.selected.1, Part::Value(_))
            && self.steps[self.selected.0].plan.replaces_contents
        {
            &self.steps[self.selected.0].plan.summary
        } else {
            label
        };
        let mut lines = preview_lines(value);
        if lines.is_empty() {
            lines.push(if value.is_empty() {
                "(empty)"
            } else {
                "(whitespace only)"
            });
        }
        Some(TextViewer::new(title, lines.into_iter()))
    }

    pub(super) fn draw(&self, frame: &mut Frame<'_>, area: Rect, scroll: usize) -> Paging {
        let width = usize::from(area.width).saturating_sub(render::LIST_CURSOR.len());
        let height = usize::from(area.height);
        let rows = self.rows(width);
        let first = scroll.min(rows.lines.len().saturating_sub(height));
        let end = first + height;
        let more = end < rows.lines.len();
        let (visible, selected) = rows.visible(first, end, width, self.selected);
        render::selected_list(frame, area, visible.into_iter(), selected);
        Paging {
            width,
            page_height: height,
            first_row: Some(first),
            more,
            ..Paging::default()
        }
    }

    pub(super) fn navigate(&mut self, action: Action, paging: &Paging, scroll: &mut usize) -> bool {
        if paging.page_height == 0 || paging.width == 0 {
            return false;
        }
        let first = paging.first_row.unwrap_or(0);
        let rows = self.rows(paging.width);
        let index = rows
            .positions
            .partition_point(|pos| pos.node < self.selected);
        let mut destination = index;
        match action {
            Action::Next => destination = (index + 1).min(rows.positions.len() - 1),
            Action::Previous => destination = index.saturating_sub(1),
            Action::Fold => {
                if !self.open.remove(&self.selected)
                    && let Some(part) = self.steps[self.selected.0].parent(self.selected.1)
                {
                    let parent = (self.selected.0, part);
                    destination = rows.positions.partition_point(|pos| pos.node < parent);
                }
            }
            Action::Unfold => {
                let group = match self.selected.1 {
                    Part::Step | Part::Initializer => true,
                    Part::Change(index) => self.steps[self.selected.0].changes[index].is_group(),
                    _ => false,
                };
                if !group {
                    return true;
                }
                if !self.open.insert(self.selected)
                    && let Some(child) = rows.positions.get(index + 1)
                    && child.node.0 == self.selected.0
                    && self.steps[child.node.0].parent(child.node.1) == Some(self.selected.1)
                {
                    destination = index + 1;
                }
            }
            Action::PageDown | Action::PageUp => {
                *scroll = if action == Action::PageDown {
                    first
                        .saturating_add(paging.page_height)
                        .min(rows.lines.len().saturating_sub(paging.page_height))
                } else {
                    first.saturating_sub(paging.page_height)
                };
                let count = rows.positions.partition_point(|pos| pos.line <= *scroll);
                self.selected = rows.positions[count.saturating_sub(1)].node;
                return true;
            }
            _ => return false,
        }
        // Folding only changes rows following the affected header.
        let position = &rows.positions[destination];
        let header = position.line;
        self.selected = position.node;
        if header < first
            || header >= first + paging.page_height
            || (action == Action::Unfold && header + 1 >= first + paging.page_height)
        {
            *scroll = header;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend, style::Modifier};

    fn screen(outline: &PlanOutline, width: usize) -> String {
        let rows = outline.rows(width);
        let end = rows.lines.len();
        let (items, _) = rows.visible(0, end, width, outline.selected);
        items
            .iter()
            .flat_map(|item| &item.lines)
            .map(|line| {
                assert!(line.width() <= width, "{line}");
                line.to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn paging_a_wrapped_replacement_keeps_its_cursor_and_folding_preserves_other_targets()
    -> std::io::Result<()> {
        let source = [b'x'; 100];
        let edit = |target, range| {
            ReviewedReplacement::from_range("f.rs", Some(target), &source, range, &"界".repeat(12))
        };
        let mut outline = PlanOutline::new(vec![PlanStep {
            summary: "Rename".into(),
            reason: "Requested".into(),
            details: vec![],
            initialized_type: None,
            replaces_contents: false,
            arguments: vec![],
            moves: vec![],
            replacements: vec![edit("f.rs#first", 0..90)?, edit("f.rs#second", 99..100)?],
        }]);
        let mut scroll = 0;
        let navigate = |outline: &mut PlanOutline, scroll: &mut usize, action| {
            let frame = Paging {
                width: 20,
                page_height: 2,
                first_row: Some(*scroll),
                ..Paging::default()
            };
            outline.navigate(action, &frame, scroll);
        };
        navigate(&mut outline, &mut scroll, Action::Unfold);
        navigate(&mut outline, &mut scroll, Action::Next); // reason
        navigate(&mut outline, &mut scroll, Action::Next); // file
        navigate(&mut outline, &mut scroll, Action::Unfold);
        navigate(&mut outline, &mut scroll, Action::Next); // first target
        navigate(&mut outline, &mut scroll, Action::Next); // second target
        navigate(&mut outline, &mut scroll, Action::Unfold);
        navigate(&mut outline, &mut scroll, Action::Previous);
        navigate(&mut outline, &mut scroll, Action::Unfold);
        navigate(&mut outline, &mut scroll, Action::Next); // range
        navigate(&mut outline, &mut scroll, Action::Next); // old
        let rows = outline.rows(20);
        let old = outline.selected;
        let narrow = screen(&outline, 20);
        assert!(
            narrow.contains("  │ ├─⚬ old:") && narrow.contains("  │ └─⚬ new:"),
            "{narrow}"
        );
        assert_eq!(narrow.matches('界').count(), 24);
        assert!(
            rows.positions
                .iter()
                .any(|pos| pos.node == old && rows.lines[pos.line].contains("old:"))
        );
        let start = scroll;
        navigate(&mut outline, &mut scroll, Action::PageDown);
        assert!(outline.selected == old && scroll > start);
        let mut terminal = Terminal::new(TestBackend::new(22, 2)).expect("terminal");
        terminal
            .draw(|frame| {
                outline.draw(frame, frame.area(), scroll);
            })
            .expect("draw page");
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 0)].symbol(), ">");
        for y in 0..2 {
            let prefix: String = (2..8).map(|x| buffer[(x, y)].symbol()).collect();
            assert_eq!(prefix, "  │ │ ");
            assert!(buffer[(8, y)].modifier.contains(Modifier::BOLD));
        }
        navigate(&mut outline, &mut scroll, Action::Fold);
        navigate(&mut outline, &mut scroll, Action::Fold);
        let rows = screen(&outline, 100);
        assert!(rows.contains("└─▾ file: f.rs"));
        assert!(rows.contains("  ├─▸ target: f.rs#first"));
        assert!(!rows.contains("range: 1:1\n"));
        assert!(rows.contains("  └─▾ target: f.rs#second") && rows.contains("range: 1:100"));
        navigate(&mut outline, &mut scroll, Action::Fold);
        navigate(&mut outline, &mut scroll, Action::Fold);
        let folded = screen(&outline, 100);
        assert!(folded.contains("└─▸ file: f.rs") && !folded.contains("target:"));
        Ok(())
    }

    #[test]
    fn named_multiline_arguments_open_separately_and_keep_the_original_values() {
        let value = "\n\tfirst │ ├─\n\n\t  second\n";
        let mut outline = PlanOutline::new(vec![PlanStep {
            summary: "Create item".into(),
            reason: "User request".into(),
            initialized_type: Some("example.item".into()),
            moves: Vec::new(),
            replacements: Vec::new(),
            replaces_contents: false,
            arguments: vec![
                ("name".into(), "example".into()),
                ("description".into(), value.into()),
                ("notes".into(), "a\nb".into()),
            ],
            details: vec!["action: @create-node".into()],
        }]);
        let original = outline.transcript();
        assert!(original.contains(value));
        let paging = Paging {
            width: 40,
            page_height: 20,
            ..Paging::default()
        };
        let mut scroll = 0;
        assert_eq!(outline.rows(40).lines.len(), 1);
        for action in [
            Action::Unfold,
            Action::Next,
            Action::Next,
            Action::Next,
            Action::Unfold,
        ] {
            outline.navigate(action, &paging, &mut scroll);
        }
        let rows = screen(&outline, 40);
        assert!(rows.contains("└─▾ argument:") && rows.contains("  ├─⚬ name: \"example\""));
        assert!(
            rows.contains("  ├─⚬ description (3 lines)") && rows.contains("  └─⚬ notes (2 lines)")
        );
        assert!(!rows.contains("second"));
        outline.navigate(Action::Next, &paging, &mut scroll);
        assert!(outline.selected == (0, Part::Value(0)));
        assert!(outline.viewer().is_none());
        outline.navigate(Action::Fold, &paging, &mut scroll);
        assert!(outline.selected == (0, Part::Initializer));
        outline.navigate(Action::Unfold, &paging, &mut scroll);
        outline.navigate(Action::Next, &paging, &mut scroll);
        assert_eq!(
            outline.viewer().expect("description").text,
            "first │ ├─\n\n  second"
        );
        outline.navigate(Action::Next, &paging, &mut scroll);
        assert_eq!(outline.viewer().expect("notes").text, "a\nb");
        assert_eq!(outline.transcript(), original);
    }
}
