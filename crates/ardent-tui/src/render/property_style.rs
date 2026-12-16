use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ops::Range;

use ardent_core::outline;
use ardent_core::properties::Property;
use ardent_core::tags::{PROPERTY_BASE, TagDefinitions, ValueType};
use ardent_core::theme::Rgb;
use ardent_core::view::{self, FieldValue, Reference};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

use super::{display, rgb};

pub(crate) fn list_items(items: impl Iterator<Item = impl AsRef<str>>) -> String {
    let mut label = String::new();
    for (index, item) in items.enumerate() {
        if index != 0 {
            label.push_str(", ");
        }
        let value = item.as_ref();
        if value.is_empty()
            || value.contains([',', '[', ']', '"', '\\'])
            || value.trim() != value
            || value.chars().any(char::is_control)
        {
            label.push_str(&format!("{value:?}"));
        } else {
            label.push_str(value);
        }
    }
    label
}

pub(crate) fn list_label(items: impl Iterator<Item = impl AsRef<str>>) -> String {
    format!("[{}]", list_items(items))
}

pub(super) fn display_property<'a>(
    property: &'a Property,
    declaration: Option<&str>,
    property_template: Option<&str>,
    doc: &crate::Document,
    tag_value: Option<&str>,
) -> Cow<'a, Property> {
    let definitions = &doc.tag_definitions;
    let mut display = Cow::Borrowed(property);
    if let Some(template) = property_template {
        template.clone_into(&mut display.to_mut().value);
    }
    if (matches!(declaration, Some("system.root.base" | PROPERTY_BASE))
        || matches!(
            declaration,
            Some("system.property.type" | "system.argument.type")
        ) && tag_value.is_some())
        && !property.name.is_empty()
        && !property.value.is_empty()
    {
        display.to_mut().value = definitions.declaration_label(&property.value);
    } else if declaration == Some("system.root.tags") && !property.name.is_empty() {
        display.to_mut().value = list_label(
            property
                .value
                .split_whitespace()
                .map(|name| definitions.declaration_label(name.trim_start_matches(['#', '@']))),
        );
    } else if tag_value == Some(property.value.as_str())
        || definitions.contains_tag(&property.value)
            && declaration
                .and_then(|key| doc.definition(key))
                .and_then(|d| d.kind())
                == Some(ValueType::Tag)
    {
        if definitions.declaration_marker(&property.value) == '@' {
            display.to_mut().value.insert(0, '@');
        }
    } else if property.value.starts_with('[')
        && declaration
            .and_then(|key| doc.definition(key))
            .and_then(|d| d.kind())
            == Some(ValueType::TagList)
        && let Some(FieldValue::Texts(ids)) = ValueType::TagList.list_parse(&property.value)
        && ids
            .iter()
            .any(|id| definitions.declaration_marker(id) == '@')
    {
        display.to_mut().value = format!(
            "[{}]",
            compact_tag_list(ids.iter().map(String::as_str), definitions)
        );
    }
    display
}

impl crate::inspector::Row<'_> {
    pub(crate) fn display_property(
        &self,
        doc: &crate::Document,
        template: Option<&str>,
    ) -> Cow<'_, Property> {
        display_property(
            &self.property,
            self.declaration.as_deref(),
            template,
            doc,
            self.tag_value(),
        )
    }
}

/// Keep bare tag names where a compact list already implies its item type.
pub(crate) fn compact_tag_list<'a>(
    ids: impl Iterator<Item = &'a str>,
    definitions: &TagDefinitions,
) -> String {
    list_items(ids.map(|id| {
        if definitions.declaration_marker(id) == '@' {
            Cow::Owned(format!("@{id}"))
        } else {
            Cow::Borrowed(id)
        }
    }))
}

/// Distinguish an empty String from the literal text "(empty)". Stored lists already include brackets.
pub(super) fn display_empty_value(
    property: &mut Cow<'_, Property>,
    doc: &crate::Document,
    key: Option<&str>,
    supplied_empty: bool,
) {
    if supplied_empty
        || (property.value == "(empty)"
            && key
                .and_then(|key| doc.definition(key))
                .and_then(|d| d.kind())
                == Some(ardent_core::tags::ValueType::String))
    {
        property.to_mut().value = super::dropdown::label(&property.value);
    }
}

pub(super) const REFERENCE_COLOR: Rgb = Rgb(244, 154, 193);

fn reference_name(path: &str, orphans: &BTreeSet<String>) -> String {
    let deleted = view::deleted_original_path(path);
    let mut name = if deleted.is_some() || orphans.contains(path) {
        String::from("×")
    } else {
        String::new()
    };
    let path = deleted.unwrap_or(path);
    let segment = match outline::parent_path(path) {
        Some(parent) => &path[parent.len() + 1..],
        None => path.rsplit('/').next().unwrap_or(path),
    };
    let mut chars = segment.chars();
    while let Some(ch) = chars.next() {
        name.push(if ch == '\\' {
            chars.next().unwrap_or(ch)
        } else {
            ch
        });
    }
    name
}

pub(super) fn compact_references(
    property: &mut Cow<'_, Property>,
    orphans: &BTreeSet<String>,
) -> Vec<(Range<usize>, Rgb)> {
    let (preview, colors) = reference_preview(&property.value, orphans);
    if let Cow::Owned(text) = preview {
        property.to_mut().value = text;
    }
    colors
}

pub(super) fn reference_markers(value: &str) -> impl Iterator<Item = (Range<usize>, &str)> {
    view::reference_ranges(value).filter_map(|range| {
        let marker = range.start - 2..range.end + 1;
        let path = Reference::path_in_text(&value[marker.clone()])?;
        Some((marker, path))
    })
}

fn reference_preview<'a>(
    value: &'a str,
    orphans: &BTreeSet<String>,
) -> (Cow<'a, str>, Vec<(Range<usize>, Rgb)>) {
    let mut text = String::new();
    let mut colors = Vec::new();
    let mut copied = 0;
    for (marker, path) in reference_markers(value) {
        text.push_str(&value[copied..marker.start]);
        let start = text.len();
        text.push_str(&reference_name(path, orphans));
        colors.push((start..text.len(), REFERENCE_COLOR));
        copied = marker.end;
    }
    if copied == 0 {
        return (Cow::Borrowed(value), colors);
    }
    text.push_str(&value[copied..]);
    (Cow::Owned(text), colors)
}

/// Build a value line for unfocused fields and completion choices.
pub(crate) fn reference_preview_line(
    value: &str,
    orphans: &BTreeSet<String>,
) -> Option<Line<'static>> {
    let (preview, colors) = reference_preview(value, orphans);
    if colors.is_empty() {
        return None;
    }
    let mut style = PropertyStyle::default();
    style.add(0, &preview, colors);
    Some(style.line(super::printable(&preview), 0))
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

    pub fn with_description_preview(
        mut self,
        label: &str,
        description: &str,
        width: usize,
        orphans: &BTreeSet<String>,
    ) -> Line<'static> {
        let (preview, colors) = reference_preview(description, orphans);
        self.add(label.len() + ": ".len(), &preview, colors);
        self.description_preview(label, &preview, width)
    }

    pub fn description_preview(
        &self,
        label: &str,
        description: &str,
        width: usize,
    ) -> Line<'static> {
        let text = format!("{label}: {}", super::printable(description));
        self.preview(&text, width)
    }

    pub fn preview(&self, text: &str, width: usize) -> Line<'static> {
        if super::prefix(text, width) == text {
            return self.line(text.into(), 0);
        }
        let dots = &"..."[..width.min(3)];
        let mut line = self.line(super::prefix(text, width - dots.len()).into(), 0);
        line.spans.push(Span::raw(dots));
        line
    }

    pub fn line(&self, text: String, start: usize) -> Line<'static> {
        if self.tags.is_empty() {
            return Line::styled(text, self.base);
        }
        let mut spans = Vec::new();
        let mut previous = 0;
        let first = self.tags.partition_point(|(range, _)| range.end <= start);
        for (range, color) in &self.tags[first..] {
            if range.start >= start + text.len() {
                break;
            }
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

pub(super) fn printable_len(text: &str) -> usize {
    text.chars().map(|ch| display(ch).len_utf8()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_saved_empty_list_displays_brackets() {
        use crate::Document;
        use ardent_core::outline::Outline;
        use ardent_core::tags::PropertyDefinition;

        let mut document =
            Document::read_only(Outline::build("demo", "note.md", b"", &[]), Vec::new());
        document.property_definitions.insert(
            "review.labels".into(),
            PropertyDefinition::new(ValueType::StringList, true),
        );
        for value in ["", "[]"] {
            let property = Property {
                name: "labels".into(),
                value: value.into(),
                inline: true,
            };
            let mut display =
                display_property(&property, Some("review.labels"), None, &document, None);
            display_empty_value(&mut display, &document, Some("review.labels"), false);
            assert_eq!(display.value, value);
        }
    }

    #[test]
    fn previews_keep_filenames_ordinals_and_escaped_node_names() {
        let property = Property {
            name: "notes".into(),
            value: r"@[dir/file.md] @[other.md#list.1/item.1] @[list.md#list.1/item.1] @[a.md#A\/B\]\#\..2] @[#deleted/0123456789abcdef0123456789abcdef/list.md#list.1/item.1] @[] @[unfinished".into(),
            inline: false,
        };
        let mut display = Cow::Borrowed(&property);
        let colors = compact_references(
            &mut display,
            &BTreeSet::from(["other.md#list.1/item.1".into()]),
        );
        assert_eq!(
            display.value,
            "file.md ×item.1 item.1 A/B]#..2 ×item.1 @[] @[unfinished"
        );
        let labels: Vec<_> = colors
            .into_iter()
            .map(|(range, color)| {
                assert_eq!(color, REFERENCE_COLOR);
                &display.value[range]
            })
            .collect();
        assert_eq!(
            labels,
            ["file.md", "×item.1", "item.1", "A/B]#..2", "×item.1"]
        );
    }
}
