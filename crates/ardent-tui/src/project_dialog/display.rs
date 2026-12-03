use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Padding, Paragraph};

use super::{Dialog, Stage};
use crate::render::{self, Paging};

impl Dialog {
    pub(crate) fn draw(&self, frame: &mut Frame<'_>, area: Rect) -> Paging {
        let area = Rect::new(
            area.x + area.width / 12,
            area.y + area.height / 10,
            area.width - 2 * (area.width / 12),
            area.height - 2 * (area.height / 10),
        );
        frame.render_widget(Clear, area);
        let block = Block::bordered()
            .border_style(Style::new().fg(Color::Cyan))
            .title(format!(" {} ", self.title))
            .padding(Padding::horizontal(1));
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let footer = match &self.stage {
            Stage::Prompt => "Enter plan | Esc cancel",
            Stage::Clarify { .. } => "Enter send answer | Esc cancel",
            Stage::Review(_) => "Accept this plan? [Y]es / [N]o",
            Stage::Properties(_, _) => "↑/↓ choose | Enter edit | Esc close",
            Stage::Value(_) => "Enter set | Esc cancel",
            Stage::Refresh(_) => "Enter retry sync | Esc close",
            Stage::LoadingActions => "Esc cancel",
            Stage::Waiting if self.worker.as_ref().is_some_and(|w| w.writing) => "Executing…",
            Stage::Waiting => "Tab return to outline | Esc cancel",
            Stage::Available(_) => "↑/↓ move | ←/→ fold/unfold | Esc close",
            Stage::Saved(_) | Stage::Updated(_) | Stage::Done => "Enter or Esc to close",
        };
        let footer: Vec<_> = render::wrapped(footer, usize::from(inner.width))
            .map(Line::from)
            .collect();
        let max_footer = if matches!(self.stage, Stage::Available(_)) {
            inner.height.saturating_sub(1)
        } else {
            inner.height
        };
        let footer_height = footer.len().min(usize::from(max_footer)) as u16;
        let [content, choice] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(footer_height)]).areas(inner);
        frame.render_widget(Paragraph::new(footer), choice);

        let mut lines = vec![format!("Target: {}", self.request.node_path)];
        match &self.stage {
            Stage::Review(plan) => {
                lines.extend(
                    plan.steps
                        .iter()
                        .enumerate()
                        .map(|(i, step)| format!("{}. {}", i + 1, step)),
                );
            }
            Stage::Available(actions) => {
                return actions.draw(frame, content, &self.request.node_path, self.scroll);
            }
            Stage::Properties(list, selected) => {
                for (i, action) in list.iter().enumerate() {
                    let marker = if i == *selected { ">" } else { " " };
                    lines.push(format!(
                        "{marker} set {} on {}",
                        action.property, action.node_path
                    ));
                }
            }
            Stage::Value(action) => {
                lines.push(format!("set {} on {}", action.property, action.node_path));
                lines.push("value (text, required)".into());
                lines.push(action.constraint.clone());
            }
            Stage::Waiting
            | Stage::LoadingActions
            | Stage::Saved(_)
            | Stage::Refresh(_)
            | Stage::Updated(_)
            | Stage::Done => lines.extend(self.log.iter().cloned()),
            Stage::Prompt => {}
            Stage::Clarify { question, .. } => lines.push(question.clone()),
        }
        let editing = matches!(
            self.stage,
            Stage::Prompt | Stage::Clarify { .. } | Stage::Value(_)
        );
        let [history, input] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(u16::from(editing))])
                .areas(content);
        if editing {
            let value = &self.input.values[0];
            let caret = review_text(&value[..self.input.caret]).len();
            frame.render_widget(
                render::editable_line(
                    String::from("> "),
                    &review_text(value),
                    caret,
                    usize::from(input.width),
                    |s, _| Line::from(s),
                ),
                input,
            );
        }
        let width = usize::from(history.width);
        for line in &mut lines {
            *line = review_text(line);
        }
        let rows = lines
            .iter()
            .flat_map(|s| render::wrapped(s, width))
            .skip(self.scroll)
            .map(Line::from);
        render::page(frame, history, rows)
    }
}

// Keep untrusted paths, progress messages and plan arguments on their own logical line.
pub(super) fn review_text(text: &str) -> String {
    let mut visible = String::new();
    for c in text.chars() {
        if c.is_control()
            || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}')
        {
            visible.extend(c.escape_unicode());
        } else {
            visible.push(c);
        }
    }
    visible
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_and_model_text_cannot_control_or_reorder_the_confirmation_screen() {
        let input = "foo\u{202e}bar\u{1b}[2J\n\u{2066}";
        assert_eq!(review_text(input), r"foo\u{202e}bar\u{1b}[2J\u{a}\u{2066}");
        assert_eq!(review_text("café العربية"), "café العربية");
    }
}
