//! Tag references in inspector rows, measured in UTF-8 bytes of the displayed value.

use std::ops::Range;

use ardent_core::tags::TagDefinitions;
use ardent_core::theme::Rgb;

use super::{Contents, Items, Row};
use crate::Document;

type ColorRange = (Range<usize>, Rgb);

impl Row<'_> {
    pub(crate) fn name_tag_color(&self, definitions: &TagDefinitions) -> Option<ColorRange> {
        definitions.property_owner_color(self.declaration.as_deref()?, &self.property.name)
    }

    pub(crate) fn value_tag_colors(&self, doc: &Document, value: &str) -> Vec<ColorRange> {
        let definitions = &doc.tag_definitions;
        let tag = |id: &str| definitions.tag_color(id).map(|color| (id.len(), color));
        let single = match &self.contents {
            Contents::Tag(id, node) => {
                let assigned = node
                    .and_then(|n| doc.tags.get(&n))
                    .and_then(|tags| tags.iter().find(|(name, _)| name == id))
                    .map(|(_, color)| *color);
                assigned
                    .or_else(|| definitions.tag_color(id))
                    .map(|color| (value.len(), color))
            }
            Contents::ChildDefault(_, _, _) if let Some(id) = self.tag_value() => {
                definitions.tag_color(id).map(|color| (value.len(), color))
            }
            Contents::AllowedType(id, _) => {
                definitions.tag_color(id).map(|color| (value.len(), color))
            }
            Contents::Declaration(id) => {
                return definitions
                    .property_owner_color(id, value)
                    .into_iter()
                    .collect();
            }
            Contents::List(Items::Tags(Some(node)), _) => {
                let entries = doc
                    .tags
                    .get(node)
                    .into_iter()
                    .flatten()
                    .map(|(id, color)| (id.as_str(), Some((id.len(), *color))));
                return list_colors(value, " ", "#", entries);
            }
            Contents::List(Items::Tags(None) | Items::DeclaredTags(_), ids) => {
                let (separator, prefix) = if self.declaration.as_deref() == Some("root.tags") {
                    (" ", "#")
                } else {
                    (", ", "")
                };
                return list_colors(
                    value,
                    separator,
                    prefix,
                    ids.iter().map(|id| (id.as_str(), tag(id))),
                );
            }
            Contents::List(Items::Properties, keys) => {
                return list_colors(
                    value,
                    ", ",
                    "",
                    keys.iter().map(|key| {
                        let owner = definitions.property_owner_color(key, key);
                        (key.as_str(), owner.map(|(range, color)| (range.end, color)))
                    }),
                );
            }
            Contents::Children(_)
            | Contents::Node(_)
            | Contents::List(Items::Children(_), _)
            | Contents::ChildDefault(..)
            | Contents::DeclaredChild(..)
            | Contents::Definition(..)
            | Contents::Action(..)
            | Contents::Argument(..)
            | Contents::Fields(_)
            | Contents::InheritedActions(_)
            | Contents::ActionEnabled { .. }
            | Contents::NodePath
            | Contents::Scalar => None,
        };
        single
            .map(|(end, color)| (0..end, color))
            .into_iter()
            .collect()
    }
}

fn list_colors<'a>(
    value: &str,
    separator: &str,
    prefix: &str,
    entries: impl Iterator<Item = (&'a str, Option<(usize, Rgb)>)>,
) -> Vec<ColorRange> {
    let mut result = Vec::new();
    let mut rest = value;
    for (index, (label, color)) in entries.enumerate() {
        if index != 0 {
            let Some(after) = rest.strip_prefix(separator) else {
                return Vec::new();
            };
            rest = after;
        }
        let start = value.len() - rest.len();
        let Some(after) = rest
            .strip_prefix(prefix)
            .and_then(|text| text.strip_prefix(label))
        else {
            return Vec::new();
        };
        if let Some((len, color)) = color {
            result.push((start..start + prefix.len() + len, color));
        }
        rest = after;
    }
    if rest.is_empty() { result } else { Vec::new() }
}
