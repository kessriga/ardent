use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, Padding, Paragraph};

use super::{Dialog, DialogKind, Invocation, Stage};
use crate::Browser;
use crate::render::{self, Paging};
use ratatui::buffer::CellWidth;
use unicode_segmentation::UnicodeSegmentation;

impl Dialog {
    pub(crate) fn draw(
        &self,
        frame: &mut Frame<'_>,
        area: Rect,
        browser: &Browser,
        scroll: usize,
    ) -> Paging {
        let actions = self.kind == DialogKind::Actions;
        let width = area.width - 2 * (area.width / 12);
        let width = if actions { width - width / 4 } else { width };
        let area = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + area.height / 10,
            width,
            area.height - 2 * (area.height / 10),
        );
        frame.render_widget(Clear, area);
        let title = match self.kind {
            DialogKind::Agent => "Ask agent".into(),
            DialogKind::Actions => action_title(&self.request.node_path, width.saturating_sub(4)),
        };
        let borders = if area.height == 3 && matches!(self.stage, Stage::Review(_)) {
            Borders::TOP | Borders::LEFT | Borders::RIGHT
        } else {
            Borders::ALL
        };
        let block = Block::default()
            .borders(borders)
            .border_style(Style::new().fg(if actions { Color::Magenta } else { Color::Cyan }))
            .title(format!(" {title} "))
            .padding(Padding::horizontal(1));
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let agent = self.kind == DialogKind::Agent;
        let list_footer;
        let full_approval = "Accept this plan? [Y]es / [N]o · q close";
        let compact_approval = "Accept? Y/N";
        let footer = match &self.stage {
            Stage::ConfirmDelete => {
                return delete_confirmation(frame, inner, &self.request.node_path, scroll);
            }
            Stage::Prompt => "Enter plan · Esc close",
            Stage::Clarify { .. } => "Enter send answer · Esc close",
            Stage::Review(_)
                if inner.height < 2 || usize::from(inner.width) < compact_approval.len() =>
            {
                frame.render_widget(Paragraph::new("Resize to review the plan"), inner);
                return Paging::default();
            }
            Stage::Review(_) if usize::from(inner.width) < full_approval.chars().count() => {
                compact_approval
            }
            Stage::Review(_) => full_approval,
            Stage::Refresh(..) => "Enter retry sync · q/Esc close",
            Stage::Done | Stage::Failed(_) | Stage::Updated(_) | Stage::LoadingActions => {
                "q/Esc close"
            }
            Stage::Waiting if self.worker.as_ref().is_some_and(|w| w.writing) => {
                "Executing… · q return to outline"
            }
            Stage::Waiting => "Tab return to outline · q/Esc cancel",
            Stage::Available(list) => {
                let mut hints = browser.keymap.list_hints(&[]);
                let enter = match list.selected_invocation() {
                    Some(Invocation::Move(_)) => Some("Enter @move-node"),
                    Some(Invocation::Delete) => Some("Enter @delete-node"),
                    Some(Invocation::Create { .. }) => Some("Enter @create-node"),
                    Some(Invocation::SetProperty { .. }) => Some("Enter @set-property"),
                    _ => None,
                };
                if let Some(enter) = enter {
                    hints.insert(0, enter.into());
                }
                list_footer = hints.join(" · ");
                &list_footer
            }
        };
        let footer: Vec<_> = render::wrapped(footer, usize::from(inner.width))
            .map(Line::from)
            .collect();
        let max_footer =
            if actions && !browser.show_key_hints && !matches!(self.stage, Stage::Refresh(..)) {
                0
            } else if actions {
                inner.height.saturating_sub(1)
            } else {
                inner.height
            };
        let footer_height = footer.len().min(usize::from(max_footer)) as u16;
        let [content, choice] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(footer_height)]).areas(inner);
        frame.render_widget(Paragraph::new(footer), choice);

        let mut lines = Vec::new();
        if !actions {
            lines.push(format!("Target: {}", self.request.node_path));
        }
        match &self.stage {
            Stage::Review(plan) => {
                let review = plan
                    .steps
                    .iter()
                    .map(|step| format!("• {}", review_text(step)))
                    .chain(lines.iter().map(|line| review_text(line)))
                    .collect::<Vec<_>>()
                    .join("\n");
                let (rows, paging) = wrapped_page(
                    &review,
                    usize::from(content.width),
                    usize::from(content.height),
                    scroll,
                );
                frame.render_widget(Paragraph::new(rows), content);
                return paging;
            }
            Stage::Waiting
            | Stage::LoadingActions
            | Stage::Refresh(..)
            | Stage::Updated(_)
            | Stage::Failed(_)
            | Stage::Done => {
                if agent {
                    lines.extend(self.log.iter().map(|message| format!("• {message}")));
                } else {
                    lines.extend(self.log.iter().cloned());
                }
            }
            Stage::Available(list) => return list.draw(frame, content, scroll),
            Stage::Prompt | Stage::ConfirmDelete => {}
            Stage::Clarify { question, .. } => lines.push(question.clone()),
        }
        let editing = matches!(self.stage, Stage::Prompt | Stage::Clarify { .. });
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
        let (rows, paging) = wrapped_page(
            &lines.join("\n"),
            width,
            usize::from(history.height),
            scroll,
        );
        frame.render_widget(Paragraph::new(rows), history);
        paging
    }
}

fn delete_confirmation(frame: &mut Frame<'_>, area: Rect, path: &str, scroll: usize) -> Paging {
    let approval = "Delete? Y/N";
    if area.height < 2 || usize::from(area.width) < approval.len() {
        frame.render_widget(Paragraph::new("Resize to confirm deletion"), area);
        return Paging::default();
    }
    let [content, choice] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);
    let question = format!("Delete {} and all its descendants?", review_text(path));
    let (rows, paging) = wrapped_page(
        &question,
        usize::from(content.width),
        usize::from(content.height),
        scroll,
    );
    frame.render_widget(Paragraph::new(rows), content);
    frame.render_widget(
        Paragraph::new(if paging.more { "PgDn: more" } else { approval }),
        choice,
    );
    paging
}

pub(super) fn wrapped_page(
    text: &str,
    width: usize,
    height: usize,
    scroll: usize,
) -> (Vec<Line<'static>>, Paging) {
    if width == 0 || height == 0 {
        return (Vec::new(), Paging::default());
    }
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
        ..Paging::default()
    };
    (visible, paging)
}

fn action_title(target: &str, width: u16) -> String {
    let path = review_text(target);
    let prefix = "Actions: ";
    let title = format!("{prefix}{path}");
    if Line::from(title.as_str()).width() <= usize::from(width) {
        return title;
    }
    // Preserve the selected node at the end of long paths.
    let prefix = if usize::from(width) > prefix.len() + 1 {
        prefix
    } else {
        ""
    };
    let mut remaining = usize::from(width).saturating_sub(prefix.len() + 1);
    let mut start = path.len();
    for (index, glyph) in path.grapheme_indices(true).rev() {
        let cells = usize::from(glyph.cell_width());
        if cells > remaining {
            break;
        }
        remaining -= cells;
        start = index;
    }
    format!("{prefix}…{}", &path[start..])
}

// Keep untrusted paths, progress messages and plan arguments on their own logical line.
pub(crate) fn review_text(text: &str) -> String {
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
