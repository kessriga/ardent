use crate::keymap::Action;
use crate::render::{self, Paging};
use ratatui::text::Line;

use super::review_text;

/// A validated operation and the arguments the reader can inspect before approval.
#[derive(Debug)]
pub struct PlanStep {
    pub summary: String,
    pub details: Vec<String>,
    pub contents: Option<String>,
}

struct Entry {
    step: PlanStep,
    open: bool,
}

pub(super) struct PlanOutline {
    entries: Vec<Entry>,
    selected: usize,
}

impl PlanOutline {
    pub(super) fn new(steps: Vec<PlanStep>) -> Self {
        let entries = steps
            .into_iter()
            .map(|step| {
                let open = step
                    .contents
                    .as_ref()
                    .is_some_and(|body| body.lines().count() <= 4 && body.len() <= 240);
                Entry { step, open }
            })
            .collect();
        Self {
            entries,
            selected: 0,
        }
    }

    pub(super) fn transcript(&self) -> String {
        self.entries
            .iter()
            .flat_map(|entry| {
                let step = &entry.step;
                std::iter::once(&step.summary)
                    .chain(&step.details)
                    .chain(&step.contents)
            })
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn rows(&self, width: usize) -> Vec<(usize, String)> {
        let mut rows = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            let selected = if index == self.selected { "›" } else { " " };
            let fold = if entry.open { "▾" } else { "▸" };
            let step = &entry.step;
            let mut label = format!(
                "{selected}{fold} {} {}",
                index + 1,
                review_text(&step.summary)
            );
            if let Some(contents) = &step.contents
                && !entry.open
            {
                let count = contents.lines().count();
                let suffix = format!(" ({count} {})", if count == 1 { "line" } else { "lines" });
                label = render::ellipsize(&label, width.saturating_sub(suffix.len())) + &suffix;
            }
            rows.push((index, render::ellipsize(&label, width)));
            if entry.open {
                let details = step.details.iter().map(String::as_str);
                // A plain host step may have a long label but no separate details.
                let plain = (step.details.is_empty() && step.contents.is_none())
                    .then_some(step.summary.as_str());
                let body = step.contents.iter().flat_map(|s| s.split('\n'));
                for line in details.chain(plain).chain(body) {
                    let safe = review_text(line);
                    if safe.is_empty() {
                        rows.push((index, String::new()));
                    } else {
                        rows.extend(
                            render::wrapped(&safe, width.saturating_sub(4).max(1))
                                .map(|part| (index, format!("    {part}"))),
                        );
                    }
                }
            }
        }
        rows
    }

    pub(super) fn page(
        &self,
        width: usize,
        height: usize,
        scroll: usize,
    ) -> (Vec<Line<'static>>, Paging) {
        let rows = self.rows(width);
        let first = scroll.min(rows.len().saturating_sub(height));
        let more = first + height < rows.len();
        let visible = rows
            .into_iter()
            .skip(first)
            .take(height)
            .map(|(_, line)| Line::from(line))
            .collect();
        (
            visible,
            Paging {
                width,
                page_height: height,
                first_row: Some(first),
                more,
                ..Paging::default()
            },
        )
    }

    pub(super) fn navigate(&mut self, action: Action, paging: &Paging, scroll: &mut usize) -> bool {
        if paging.page_height == 0 || paging.width == 0 {
            return false;
        }
        let first = paging.first_row.unwrap_or(0);
        match action {
            Action::Next => self.selected = (self.selected + 1).min(self.entries.len() - 1),
            Action::Previous => self.selected = self.selected.saturating_sub(1),
            Action::Fold | Action::Unfold => {
                self.entries[self.selected].open = action == Action::Unfold
            }
            Action::PageDown | Action::PageUp => {
                let rows = self.rows(paging.width);
                *scroll = if action == Action::PageDown {
                    first
                        .saturating_add(paging.page_height)
                        .min(rows.len().saturating_sub(paging.page_height))
                } else {
                    first.saturating_sub(paging.page_height)
                };
                self.selected = rows[*scroll].0;
                return true;
            }
            _ => return false,
        }
        let rows = self.rows(paging.width);
        let header = rows.partition_point(|(owner, _)| *owner < self.selected);
        if header < first
            || header >= first + paging.page_height
            || (action == Action::Unfold && header + 1 >= first + paging.page_height)
        {
            *scroll = header;
        }
        true
    }
}
