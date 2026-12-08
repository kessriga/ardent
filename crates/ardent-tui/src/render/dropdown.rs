//! Draw completion choices at the edited value, opening upward near the bottom of the pane.

use std::collections::BTreeSet;

use super::property_style::reference_markers;
use crate::value_choices::ValueChoices;
use ardent_core::tags::ValueType;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, ListState};

pub(crate) fn label(value: &str) -> String {
    match value {
        "" => "(empty)".into(),
        text if reference_markers(text).next().is_some() => super::printable(text),
        text if text == "(empty)"
            || text.trim() != text
            || !text.escape_debug().eq(text.chars()) =>
        {
            format!("{text:?}")
        }
        text => text.to_owned(),
    }
}

pub(crate) fn value_label(kind: ValueType, value: &str) -> String {
    if kind == ValueType::Tag && !value.is_empty() {
        format!("#{}", label(value))
    } else {
        label(value)
    }
}

pub(crate) fn choice_line(
    kind: ValueType,
    value: &str,
    focused: bool,
    orphans: &BTreeSet<String>,
) -> Line<'static> {
    if kind == ValueType::Reference
        && !focused
        && let Some(line) = super::reference_preview_line(value, orphans)
    {
        return line;
    }
    Line::raw(value_label(kind, value))
}

pub(crate) fn values(
    frame: &mut Frame<'_>,
    pane: Rect,
    row: usize,
    column: usize,
    choices: &ValueChoices,
    orphans: &BTreeSet<String>,
    visible_rows: u16,
) {
    let chosen = choices.selected();
    let values = choices.suggestions();
    let create = choices.creation_name();
    let empty = create.is_none() && values.len() == 0;
    let labels = create
        .into_iter()
        .map(|name| Line::raw(format!("Create {}", value_label(choices.kind, name))))
        .chain(values.enumerate().map(|(index, value)| {
            choice_line(
                choices.kind,
                value,
                index + usize::from(create.is_some()) == chosen,
                orphans,
            )
        }))
        .chain(empty.then(|| choices.empty_message().into()));
    draw(
        frame,
        pane,
        row,
        column,
        labels,
        (!empty).then_some(chosen),
        visible_rows,
    );
}

pub(crate) fn draw(
    frame: &mut Frame<'_>,
    pane: Rect,
    row: usize,
    column: usize,
    labels: impl Iterator<Item = Line<'static>>,
    chosen: Option<usize>,
    visible_rows: u16,
) {
    if pane.is_empty() {
        return;
    }
    let labels: Vec<_> = labels.collect();
    let longest = labels.iter().map(Line::width).max().unwrap_or(0);
    let width = (longest + 2).min(usize::from(pane.width)) as u16;
    let x = column
        .saturating_sub(1)
        .min(usize::from(pane.width - width)) as u16;
    let anchor = row.min(usize::from(pane.height - 1)) as u16;
    let below = pane.height - anchor - 1;
    let wanted = labels.len().min(usize::from(visible_rows)) as u16;
    let (top, height) = if below >= wanted || below >= anchor {
        ((anchor + 1).min(pane.height - 1), wanted.min(below.max(1)))
    } else {
        let height = wanted.min(anchor);
        (anchor - height, height)
    };
    let area = Rect::new(pane.x + x, pane.y + top, width, height);
    let pad = usize::from(width > 2);
    let items = labels.into_iter().map(|mut line| {
        if pad != 0 {
            line.spans.insert(0, Span::raw(" "));
        }
        line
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
