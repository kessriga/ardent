//! Draw completion choices at the edited value, opening upward near the bottom of the pane.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Clear, List, ListState};

pub(crate) fn label(value: &str) -> String {
    match value {
        "" => "(empty)".into(),
        text if text == "(empty)"
            || text.trim() != text
            || !text.escape_debug().eq(text.chars()) =>
        {
            format!("{text:?}")
        }
        text => text.to_owned(),
    }
}

pub(super) fn values(
    frame: &mut Frame<'_>,
    pane: Rect,
    row: usize,
    column: usize,
    (values, chosen): (&[String], usize),
) {
    let labels = values
        .iter()
        .map(|value| label(value))
        .chain(values.is_empty().then(|| "No allowed values".into()));
    draw(
        frame,
        pane,
        row,
        column,
        labels,
        (!values.is_empty()).then_some(chosen),
    );
}

pub(super) fn draw(
    frame: &mut Frame<'_>,
    pane: Rect,
    row: usize,
    column: usize,
    labels: impl Iterator<Item = String>,
    chosen: Option<usize>,
) {
    if pane.is_empty() {
        return;
    }
    let labels: Vec<_> = labels.collect();
    let longest = labels
        .iter()
        .map(|s| Line::from(s.as_str()).width())
        .max()
        .unwrap_or(0);
    let width = (longest + 2).min(usize::from(pane.width)) as u16;
    let x = column
        .saturating_sub(1)
        .min(usize::from(pane.width - width)) as u16;
    let anchor = row.min(usize::from(pane.height - 1)) as u16;
    let below = pane.height - anchor - 1;
    let wanted = labels.len().min(8) as u16;
    let (top, height) = if below >= wanted || below >= anchor {
        ((anchor + 1).min(pane.height - 1), wanted.min(below.max(1)))
    } else {
        let height = wanted.min(anchor);
        (anchor - height, height)
    };
    let area = Rect::new(pane.x + x, pane.y + top, width, height);
    let pad = usize::from(width > 2);
    let items = labels.iter().map(|label| {
        let text = super::prefix(label, usize::from(width) - 2 * pad);
        if pad == 0 {
            text.to_owned()
        } else {
            format!(" {text}")
        }
    });
    let list = List::new(items)
        .style(
            Style::new()
                .fg(Color::Rgb(201, 209, 231))
                .bg(Color::Rgb(31, 35, 51)),
        )
        .highlight_style(
            Style::new()
                .fg(Color::White)
                .bg(Color::Rgb(59, 69, 93))
                .add_modifier(Modifier::BOLD),
        );
    frame.render_widget(Clear, area);
    frame.render_stateful_widget(list, area, &mut ListState::default().with_selected(chosen));
}
