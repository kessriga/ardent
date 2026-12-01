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

    pub(crate) fn value_tag_colors(&self, doc: &Document) -> Vec<ColorRange> {
        let definitions = &doc.tag_definitions;
        let value = self.property.value.as_str();
        let tag = |id: &str| definitions.tag_color(id).map(|color| (id.len(), color));
        let single = match &self.contents {
            Contents::Tag(id, node) | Contents::TagLeaf(id, node) => {
                let assigned = node
                    .and_then(|n| doc.tags.get(&n))
                    .and_then(|tags| tags.iter().find(|(name, _)| name == id))
                    .map(|(_, color)| (id.len(), *color));
                assigned.or_else(|| tag(id))
            }
            Contents::ChildName(id) => tag(id),
            Contents::Node(child) => tag(&child.name),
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
            Contents::List(Items::Tags(None) | Items::Children, ids) => {
                return list_colors(value, ", ", "", ids.iter().map(|id| (id.as_str(), tag(id))));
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
            Contents::Children(children) => {
                return list_colors(
                    value,
                    ", ",
                    "",
                    children.iter().map(|child| {
                        (
                            doc.outline.nodes[child.index].label.as_str(),
                            tag(&child.name),
                        )
                    }),
                );
            }
            Contents::Definition(..) | Contents::Scalar => None,
        };
        single
            .map(|(end, color)| (0..end, color))
            .into_iter()
            .collect()
    }
}

/// Use each entry's original length. Child names may themselves contain commas or multibyte characters.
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
