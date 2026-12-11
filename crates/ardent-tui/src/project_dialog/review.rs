use std::collections::BTreeSet;

use ardent_core::actions::{ReviewedMove, ReviewedReplacement};
use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::layout::Rect;

use super::review_text;
use crate::keymap::{Action, Context, Keymap};
use crate::render::{self, PROPERTY_MARKER, Paging};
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
    Replacement(usize),
}

type Node = (usize, Part);

impl PlanStep {
    fn parent(&self, part: Part) -> Option<Part> {
        match part {
            Part::Step => None,
            Part::Value(_) if self.initialized_type.is_some() => Some(Part::Initializer),
            _ => Some(Part::Step),
        }
    }
}

pub(super) struct PlanOutline {
    steps: Vec<PlanStep>,
    open: BTreeSet<Node>,
    selected: Node,
}

#[derive(Default)]
struct Rows {
    lines: Vec<String>,
    positions: Vec<(Node, usize)>,
}

impl Rows {
    fn header(&mut self, node: Node, label: &str, width: usize) {
        self.positions.push((node, self.lines.len()));
        self.lines.push(render::ellipsize(label, width));
    }

    fn text(&mut self, prefix: &str, text: &str, width: usize) {
        if text.is_empty() {
            self.lines.push(String::new());
        } else {
            self.lines.extend(
                render::wrapped(
                    &review_text(text),
                    width.saturating_sub(prefix.len()).max(1),
                )
                .map(|part| format!("{prefix}{part}")),
            );
        }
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
    pub(super) fn new(steps: Vec<PlanStep>) -> Self {
        Self {
            steps,
            open: BTreeSet::new(),
            selected: (0, Part::Step),
        }
    }

    pub(super) fn transcript(&self) -> String {
        let mut lines = Vec::new();
        for step in &self.steps {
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
            lines.extend(crate::replacement_review::lines(
                &step.replacements,
                &step.moves,
            ));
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
        for (index, step) in self.steps.iter().enumerate() {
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
                rows.header(node, &label, width);
                continue;
            }
            rows.header(node, &label, width);
            for (i, detail) in step.details.iter().enumerate() {
                rows.positions
                    .push(((index, Part::Detail(i)), rows.lines.len()));
                rows.text("  ", &format!("{PROPERTY_MARKER} {detail}"), width);
            }
            rows.positions
                .push(((index, Part::Reason), rows.lines.len()));
            let reason = if step.reason.contains('\n') {
                line_count(step.reason.lines().count())
            } else {
                step.reason.clone()
            };
            rows.text("  ", &format!("{PROPERTY_MARKER} reason: {reason}"), width);
            let fields_visible = if let Some(kind) = &step.initialized_type {
                let group = (index, Part::Initializer);
                let header = format!("  {} argument: {kind:?}", self.marker(group));
                rows.positions.push((group, rows.lines.len()));
                rows.text("", &header, width);
                self.open.contains(&group)
            } else {
                true
            };
            if fields_visible {
                for (i, (label, value)) in step.arguments.iter().enumerate() {
                    self.argument_rows(&mut rows, (index, Part::Value(i)), label, value, width);
                }
            }
            for (i, line) in crate::replacement_review::lines(&step.replacements, &step.moves)
                .into_iter()
                .enumerate()
            {
                rows.positions
                    .push(((index, Part::Replacement(i)), rows.lines.len()));
                rows.text("  ", &line, width);
            }
            if step.arguments.is_empty()
                && step.details.is_empty()
                && step.replacements.is_empty()
                && step.moves.is_empty()
            {
                rows.text("    ", &step.summary, width);
            }
        }
        rows
    }

    fn argument_rows(&self, rows: &mut Rows, node: Node, label: &str, value: &str, width: usize) {
        let step = &self.steps[node.0];
        let indent = if step.initialized_type.is_some() {
            "    "
        } else {
            "  "
        };
        rows.positions.push((node, rows.lines.len()));
        if !step.replaces_contents && !value.contains('\n') {
            rows.text(
                indent,
                &format!("{PROPERTY_MARKER} {label}: {value:?}"),
                width,
            );
            return;
        }
        let header = format!(
            "{indent}{PROPERTY_MARKER} {} {}",
            review_text(label),
            line_count(preview_lines(value).len())
        );
        rows.text("", &header, width);
    }

    pub(super) fn selected_text(&self) -> Option<(&str, &str)> {
        let (idx, part) = self.selected;
        let step = &self.steps[idx];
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
            && self.steps[self.selected.0].replaces_contents
        {
            &self.steps[self.selected.0].summary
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
        let selected = rows
            .positions
            .iter()
            .enumerate()
            .find_map(|(i, &(node, start))| {
                let stop = rows
                    .positions
                    .get(i + 1)
                    .map_or(rows.lines.len(), |&(_, row)| row);
                (node == self.selected && start < end && first < stop)
                    .then(|| start.saturating_sub(first))
            });
        let visible = rows.lines.into_iter().skip(first).take(height);
        render::selected_list(frame, area, visible, selected);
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
            .partition_point(|(node, _)| *node < self.selected);
        let mut destination = index;
        match action {
            Action::Next => destination = (index + 1).min(rows.positions.len() - 1),
            Action::Previous => destination = index.saturating_sub(1),
            Action::Fold => {
                if !self.open.remove(&self.selected)
                    && let Some(part) = self.steps[self.selected.0].parent(self.selected.1)
                {
                    let parent = (self.selected.0, part);
                    destination = rows.positions.partition_point(|(node, _)| *node < parent);
                }
            }
            Action::Unfold => {
                if matches!(
                    self.selected.1,
                    Part::Detail(_) | Part::Reason | Part::Value(_) | Part::Replacement(_)
                ) {
                    return true;
                }
                if !self.open.insert(self.selected)
                    && let Some(((step, part), _)) = rows.positions.get(index + 1)
                    && *step == self.selected.0
                    && self.steps[*step].parent(*part) == Some(self.selected.1)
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
                let count = rows.positions.partition_point(|(_, row)| *row <= *scroll);
                self.selected = rows.positions[count.saturating_sub(1)].0;
                return true;
            }
            _ => return false,
        }
        // Folding only changes rows following the affected header.
        let (node, header) = rows.positions[destination];
        self.selected = node;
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

    #[test]
    fn named_multiline_arguments_open_separately_and_keep_the_original_values() {
        let value = "\n\tfirst\n\n\t  second\n";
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
            details: vec!["action: create-node".into()],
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
        let rows = outline.rows(40).lines.join("\n");
        assert!(rows.contains("⚬ name: \"example\"") && rows.contains("⚬ description (3 lines)"));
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
            "first\n\n  second"
        );
        outline.navigate(Action::Next, &paging, &mut scroll);
        assert_eq!(outline.viewer().expect("notes").text, "a\nb");
        assert_eq!(outline.transcript(), original);
    }
}
