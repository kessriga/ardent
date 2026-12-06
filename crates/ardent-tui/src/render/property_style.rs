use std::borrow::Cow;
use std::ops::Range;

use ardent_core::properties::Property;
use ardent_core::theme::Rgb;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

use super::{display, rgb};

pub(super) fn display_property<'a>(
    property: &'a Property,
    declaration: Option<&str>,
) -> Cow<'a, Property> {
    let mut display = Cow::Borrowed(property);
    if declaration == Some("root.type") && !property.name.is_empty() && !property.value.is_empty() {
        display.to_mut().value.insert(0, '#');
    }
    display
}

#[derive(Default)]
pub(super) struct PropertyStyle {
    base: Style,
    tags: Vec<(Range<usize>, Rgb)>,
}

impl PropertyStyle {
    pub fn new(
        read_only: bool,
        prefix: &str,
        property: &Property,
        name_tag: Option<(Range<usize>, Rgb)>,
        value_tags: Vec<(Range<usize>, Rgb)>,
    ) -> Self {
        let mut style = Self::default();
        if read_only {
            style.base = Color::DarkGray.into();
        }
        style.add(prefix.len(), &property.name, name_tag);
        if !value_tags.is_empty() {
            let start = if property.name.is_empty() {
                prefix.len()
            } else {
                prefix.len() + printable_len(&property.name) + ": ".len()
            };
            style.add(start, &property.value, value_tags);
        }
        style
    }

    /// Convert ordered ranges in raw text to byte positions in the printable line used for wrapping.
    fn add(
        &mut self,
        mut start: usize,
        text: &str,
        tags: impl IntoIterator<Item = (Range<usize>, Rgb)>,
    ) {
        let mut previous = 0;
        for (range, color) in tags {
            start += printable_len(&text[previous..range.start]);
            let end = start + printable_len(&text[range.clone()]);
            self.tags.push((start..end, color));
            previous = range.end;
            start = end;
        }
    }

    pub fn at(&self, byte: usize) -> Style {
        let i = self.tags.partition_point(|(range, _)| range.end <= byte);
        self.tags
            .get(i)
            .filter(|(range, _)| range.contains(&byte))
            .map_or(self.base, |(_, color)| self.base.fg(rgb(color)))
    }

    pub fn description_preview(
        &self,
        label: &str,
        description: &str,
        width: usize,
    ) -> Line<'static> {
        let preview = super::description_preview(label, description, width);
        if let Some(text) = preview.strip_suffix('…') {
            let mut line = self.line(text.into(), 0);
            line.spans.push(Span::raw("…"));
            return line;
        }
        self.line(preview, 0)
    }

    pub fn line(&self, text: String, start: usize) -> Line<'static> {
        if self.tags.is_empty() {
            return Line::styled(text, self.base);
        }
        let mut spans = Vec::new();
        let mut previous = 0;
        for (range, color) in &self.tags {
            let a = range.start.saturating_sub(start).min(text.len());
            let b = range.end.saturating_sub(start).min(text.len());
            if a >= b {
                continue;
            }
            if previous < a {
                spans.push(Span::raw(text[previous..a].to_owned()));
            }
            spans.push(Span::styled(text[a..b].to_owned(), rgb(color)));
            previous = b;
        }
        if previous < text.len() {
            spans.push(Span::raw(text[previous..].to_owned()));
        }
        Line::from(spans).style(self.base)
    }
}

/// Headers use the same semantic ranges as property rows.
pub(super) fn tag_label(text: &str, tag: Option<(Range<usize>, Rgb)>) -> Line<'static> {
    let mut style = PropertyStyle::default();
    style.add(0, text, tag);
    style.line(super::printable(text), 0)
}

fn printable_len(text: &str) -> usize {
    text.chars().map(|ch| display(ch).len_utf8()).sum()
}
