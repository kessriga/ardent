use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, Padding, Paragraph};

use super::{
    ConversationTurn, DecisionKeys, Dialog, DialogKind, Invocation, Stage, WorkspaceCommand,
};
use crate::keymap::Context;
use crate::render::{self, Paging};
use crate::{Action, Browser};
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
        if matches!(self.stage, Stage::ConfirmDelete) {
            let target = format!("Delete {}", review_text(&self.request.node_path));
            let consequence = "and all its descendants?";
            let width = usize::from(render::confirmation_text_width(area));
            let separator = if Line::from(target.as_str()).width() + 1 + consequence.len() > width {
                '\n'
            } else {
                ' '
            };
            let question = format!("{target}{separator}{consequence}");
            return render::confirmation(
                frame,
                area,
                " Confirm deletion ",
                &question,
                "Delete? Y/N",
                scroll,
            );
        }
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
            DialogKind::Agent => target_title(
                "Ask agent: ",
                &self.request.node_path,
                width.saturating_sub(4),
            ),
            DialogKind::Actions => target_title(
                "Actions: ",
                &self.request.node_path,
                width.saturating_sub(4),
            ),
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
        let approval;
        let review_footer;
        let compact_approval;
        let footer = match &self.stage {
            Stage::ConfirmDelete => "Delete? Y/N",
            Stage::WorkspaceInputs(WorkspaceCommand::Rename(_)) => "Enter preview · Esc cancel",
            Stage::WorkspaceInputs(_) => "Tab next argument · Enter preview · Esc cancel",
            Stage::Prompt | Stage::Answer(_) => "Enter send · PgUp/PgDn history · Esc close",
            Stage::Clarify { .. } => "Enter send answer · Ctrl+G cancel request · Esc hide",
            Stage::Review(plan) => {
                if let Some(choices) = DecisionKeys::new(&browser.keymap).choices() {
                    approval = if agent {
                        format!("Accept whole plan? {choices}")
                    } else {
                        format!("Apply reviewed edit? {choices}")
                    };
                    compact_approval = format!("Accept? {choices}");
                } else {
                    approval = "No free approval key · Esc close".to_owned();
                    compact_approval = "Esc close".to_owned();
                }
                if inner.height < 2 || usize::from(inner.width) < compact_approval.len() {
                    frame.render_widget(Paragraph::new("Resize to review the plan"), inner);
                    return Paging::default();
                }
                let view_hint = plan.outline.selected_text().and_then(|_| {
                    browser
                        .keymap
                        .hint(Context::Properties, &[Action::ViewText], "view")
                });
                let mut hints = browser.keymap.list_hints(&[]);
                hints.extend(view_hint.iter().cloned());
                hints.push(approval.clone());
                review_footer = hints.join(" · ");
                if Line::from(review_footer.as_str()).width() <= usize::from(inner.width) {
                    &review_footer
                } else if let Some(hint) = view_hint
                    && hint.len() + 3 + compact_approval.len() <= usize::from(inner.width)
                {
                    list_footer = format!("{hint} · {compact_approval}");
                    &list_footer
                } else if approval.len() <= usize::from(inner.width) {
                    &approval
                } else {
                    &compact_approval
                }
            }
            Stage::Refresh(..) if agent => "Enter retry sync · Esc hide · q dismiss",
            Stage::Refresh(..) => "Enter retry sync · q/Esc close",
            Stage::Done | Stage::Failed(_) | Stage::Updated(_) if agent => {
                "Enter continue · q/Esc close"
            }
            Stage::Done | Stage::Failed(_) | Stage::Updated(_) | Stage::LoadingActions => {
                "q/Esc close"
            }
            Stage::Waiting if self.worker.as_ref().is_some_and(|w| w.writing) => {
                "Executing… · q return to outline"
            }
            Stage::Waiting => "Esc/Tab return to outline · q cancel",
            Stage::Available(list) => {
                let mut hints = browser.keymap.list_hints(&[]);
                let enter = match list.selected_invocation() {
                    Some(Invocation::Workspace(_)) => Some("Enter choose action"),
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
        let max_footer = if actions
            && !browser.show_key_hints
            && !matches!(
                self.stage,
                Stage::Refresh(..) | Stage::Review(_) | Stage::WorkspaceInputs(_)
            ) {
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
        match &self.stage {
            Stage::Review(plan) => return plan.outline.draw(frame, content, scroll),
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
            Stage::WorkspaceInputs(WorkspaceCommand::Offered(offer)) => {
                lines.push(format!("@{} on {}", offer.id, offer.node_path));
                for (parameter, value) in offer.arguments.iter().zip(&self.input.values) {
                    lines.push(format!(
                        "{} ({}): {:?}",
                        parameter.name, parameter.value_type, value
                    ));
                }
            }
            Stage::Prompt
            | Stage::Answer(_)
            | Stage::Clarify { .. }
            | Stage::ConfirmDelete
            | Stage::WorkspaceInputs(WorkspaceCommand::Rename(_)) => {}
        }
        let editing = matches!(
            self.stage,
            Stage::Prompt | Stage::Clarify { .. } | Stage::WorkspaceInputs(_)
        );
        let [history, input] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(u16::from(editing))])
                .areas(content);
        if editing {
            let prefix = match &self.stage {
                Stage::WorkspaceInputs(WorkspaceCommand::Offered(offer)) => {
                    format!("{}: ", review_text(&offer.arguments[self.input.focus].name))
                }
                Stage::WorkspaceInputs(WorkspaceCommand::Rename(_)) => "new-name: ".into(),
                _ => "> ".to_owned(),
            };
            frame.render_widget(super::input_line(&self.input, &prefix, input.width), input);
            render::show_bar_cursor(frame, input);
        }
        let width = usize::from(history.width);
        let height = usize::from(history.height);
        let progress = lines
            .iter()
            .map(|line| review_text(line))
            .collect::<Vec<_>>()
            .join("\n");
        let (rows, paging) = if agent {
            self.transcript_rows.borrow_mut().page(
                &browser.conversation,
                &progress,
                width,
                height,
                scroll,
            )
        } else {
            render::wrapped_page(&progress, width, height, scroll)
        };
        frame.render_widget(Paragraph::new(rows), history);
        paging
    }
}

#[derive(Default)]
pub(super) struct TranscriptRows {
    width: usize,
    turns: usize,
    rows: Vec<String>,
}

impl TranscriptRows {
    fn page(
        &mut self,
        turns: &[ConversationTurn],
        progress: &str,
        width: usize,
        height: usize,
        scroll: usize,
    ) -> (Vec<Line<'static>>, Paging) {
        if width == 0 || height == 0 {
            return (Vec::new(), Paging::default());
        }
        // Turns are append-only for the lifetime of the browser.
        if self.width != width || self.turns != turns.len() {
            let text = super::conversation::transcript_lines(turns).join("\n");
            self.rows = render::wrapped(&text, width).collect();
            self.width = width;
            self.turns = turns.len();
        }
        let progress: Vec<_> = render::wrapped(progress, width).collect();
        let total = self.rows.len() + progress.len();
        let first = if scroll >= total {
            total.saturating_sub(height)
        } else {
            scroll
        };
        let rows = self.rows[first.min(self.rows.len())..]
            .iter()
            .chain(progress.iter().skip(first.saturating_sub(self.rows.len())))
            .take(height)
            .cloned()
            .map(Line::from)
            .collect();
        (
            rows,
            Paging {
                page_height: height,
                width,
                first_row: Some(first),
                more: first.saturating_add(height) < total,
                ..Paging::default()
            },
        )
    }
}

fn target_title(prefix: &str, target: &str, width: u16) -> String {
    let path = review_text(target);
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
