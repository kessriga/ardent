use std::collections::BTreeSet;

use ratatui::Frame;
use ratatui::layout::Rect;

use super::review_text;
use crate::keymap::Action;
use crate::render::{self, PROPERTY_MARKER, Paging};

/// A validated operation and the arguments the reader can inspect before approval.
#[derive(Debug)]
pub struct PlanStep {
    pub summary: String,
    pub details: Vec<String>,
    /// When present, the argument rows initialize this child type.
    pub initialized_type: Option<String>,
    pub replaces_contents: bool,
    /// Field labels paired with the original values in execution order.
    pub arguments: Vec<(String, String)>,
}

// Variant order matches the order of the visible headers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Step,
    Initializer,
    Value(usize),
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
    headers: Vec<(Node, usize)>,
}

impl Rows {
    fn header(&mut self, node: Node, label: &str, width: usize) {
        self.headers.push((node, self.lines.len()));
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
    let lines: Vec<_> = value.lines().collect();
    let blank = |line: &&str| line.trim_matches([' ', '\t']).is_empty();
    let Some(start) = lines.iter().position(|line| !blank(line)) else {
        return Vec::new();
    };
    let end = lines.iter().rposition(|line| !blank(line)).unwrap_or(start);
    let lines = &lines[start..=end];
    let first = lines[0];
    let mut margin = &first[..first.len() - first.trim_start_matches([' ', '\t']).len()];
    for line in lines.iter().filter(|line| !blank(line)) {
        let shared = margin
            .bytes()
            .zip(line.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        margin = &margin[..shared];
    }
    lines
        .iter()
        .map(|line| {
            if blank(line) {
                ""
            } else {
                &line[margin.len()..]
            }
        })
        .collect()
}

fn line_count(lines: usize) -> String {
    format!("({lines} {})", if lines == 1 { "line" } else { "lines" })
}

impl PlanOutline {
    pub(super) fn new(steps: Vec<PlanStep>) -> Self {
        let mut open = BTreeSet::new();
        for (index, step) in steps.iter().enumerate() {
            for (i, (_, value)) in step.arguments.iter().enumerate() {
                if (step.replaces_contents || value.contains('\n'))
                    && value.len() <= 240
                    && preview_lines(value).len() <= 4
                {
                    open.insert((index, Part::Step));
                    if step.initialized_type.is_some() {
                        open.insert((index, Part::Initializer));
                    }
                    open.insert((index, Part::Value(i)));
                }
            }
        }
        Self {
            steps,
            open,
            selected: (0, Part::Step),
        }
    }

    pub(super) fn transcript(&self) -> String {
        let mut lines = Vec::new();
        for step in &self.steps {
            lines.push(step.summary.clone());
            lines.extend(step.details.iter().cloned());
            if let Some(kind) = &step.initialized_type {
                lines.push(format!("Argument: {kind:?}"));
            }
            lines.extend(
                step.arguments
                    .iter()
                    .map(|(label, value)| format!("{label}: {value}")),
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
            let fields_visible = if let Some(kind) = &step.initialized_type {
                let group = (index, Part::Initializer);
                let header = format!("  {} Argument: {kind:?}", self.marker(group));
                rows.headers.push((group, rows.lines.len()));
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
            for detail in &step.details {
                rows.text("    ", detail, width);
            }
            if step.arguments.is_empty() && step.details.is_empty() {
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
        if !step.replaces_contents && !value.contains('\n') {
            rows.text(
                &format!("{indent}  "),
                &format!("{PROPERTY_MARKER} {label}: {value:?}"),
                width,
            );
            return;
        }
        let lines = preview_lines(value);
        let header = format!(
            "{indent}{} {} {}",
            self.marker(node),
            review_text(label),
            line_count(lines.len())
        );
        rows.headers.push((node, rows.lines.len()));
        rows.text("", &header, width);
        if self.open.contains(&node) {
            if lines.is_empty() {
                rows.text(
                    "",
                    if value.is_empty() {
                        "(empty)"
                    } else {
                        "(whitespace only)"
                    },
                    width,
                );
            }
            for line in lines {
                rows.text("", line, width);
            }
        }
    }

    pub(super) fn draw(&self, frame: &mut Frame<'_>, area: Rect, scroll: usize) -> Paging {
        let width = usize::from(area.width).saturating_sub(render::LIST_CURSOR.len());
        let height = usize::from(area.height);
        let rows = self.rows(width);
        let first = scroll.min(rows.lines.len().saturating_sub(height));
        let end = first + height;
        let more = end < rows.lines.len();
        let selected = rows
            .headers
            .iter()
            .find(|(node, row)| *node == self.selected && (first..end).contains(row))
            .map(|(_, row)| row - first);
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
            .headers
            .partition_point(|(node, _)| *node < self.selected);
        let mut destination = index;
        match action {
            Action::Next => destination = (index + 1).min(rows.headers.len() - 1),
            Action::Previous => destination = index.saturating_sub(1),
            Action::Fold => {
                if !self.open.remove(&self.selected)
                    && let Some(part) = self.steps[self.selected.0].parent(self.selected.1)
                {
                    let parent = (self.selected.0, part);
                    destination = rows.headers.partition_point(|(node, _)| *node < parent);
                }
            }
            Action::Unfold => {
                if !self.open.insert(self.selected)
                    && let Some(((step, part), _)) = rows.headers.get(index + 1)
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
                let count = rows.headers.partition_point(|(_, row)| *row <= *scroll);
                self.selected = rows.headers[count.saturating_sub(1)].0;
                return true;
            }
            _ => return false,
        }
        // Folding only changes rows following the affected header.
        let (node, header) = rows.headers[destination];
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
    fn named_multiline_arguments_fold_separately_and_keep_the_original_values() {
        let value = "\n\tfirst\n\n\t  second\n";
        let mut outline = PlanOutline::new(vec![PlanStep {
            summary: "Create item".into(),
            initialized_type: Some("example.item".into()),
            replaces_contents: false,
            arguments: vec![
                ("name".into(), "example".into()),
                ("description".into(), value.into()),
                ("notes".into(), "a\nb".into()),
            ],
            details: vec!["Action: create-node".into()],
        }]);
        let original = outline.transcript();
        assert!(original.contains(value));
        let paging = Paging {
            width: 40,
            page_height: 20,
            ..Paging::default()
        };
        let rows = outline.rows(paging.width).lines;
        assert!(rows.iter().any(|r| r.contains("⚬ name: \"example\"")));
        assert!(rows.windows(3).any(|r| r == ["first", "", "  second"]));
        let mut scroll = 0;
        outline.navigate(Action::Unfold, &paging, &mut scroll);
        outline.navigate(Action::Unfold, &paging, &mut scroll);
        outline.navigate(Action::Fold, &paging, &mut scroll);
        let rows = outline.rows(40).lines.join("\n");
        assert!(outline.selected == (0, Part::Value(1)));
        assert!(rows.contains("▸ description (3 lines)") && !rows.contains("second"));
        assert!(rows.contains("▾ notes (2 lines)\na\nb"));
        outline.navigate(Action::Fold, &paging, &mut scroll);
        outline.navigate(Action::Fold, &paging, &mut scroll);
        let rows = outline.rows(40).lines.join("\n");
        assert!(outline.selected == (0, Part::Initializer));
        assert!(
            rows.contains("▸ Argument: \"example.item\"") && rows.contains("Action: create-node")
        );
        assert!(!rows.contains("description") && !rows.contains("notes"));
        outline.navigate(Action::Unfold, &paging, &mut scroll);
        let rows = outline.rows(40).lines.join("\n");
        assert!(rows.contains("▸ description") && rows.contains("▾ notes"));
        assert_eq!(outline.transcript(), original);
    }
}
