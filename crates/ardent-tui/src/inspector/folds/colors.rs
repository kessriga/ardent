//! Tag references in inspector rows, measured in UTF-8 bytes of the displayed value.

use std::ops::Range;

use ardent_core::properties::DeclarationField;
use ardent_core::tags::{TagDefinitions, ValueType};
use ardent_core::theme::Rgb;

use super::{Contents, Items, Row};
use crate::Document;

type ColorRange = (Range<usize>, Rgb);

impl Row<'_> {
    pub(crate) fn color_preview(
        &self,
        doc: &Document,
        draft: Option<&str>,
    ) -> Option<(Rgb, String)> {
        let value = draft.unwrap_or(&self.property.value);
        if !value.starts_with('#') {
            return None;
        }
        let owner = self
            .declaration_owner()
            .and_then(|(owner, field)| (field == DeclarationField::TagColor).then_some(owner));
        if owner.is_none()
            && doc.definition(self.declaration.as_deref()?)?.kind()? != ValueType::Color
        {
            return None;
        }
        let color = Rgb::try_from(value.to_owned()).ok()?;
        let label = owner.map_or_else(
            || color.to_string(),
            |owner| doc.tag_definitions.declaration_label(owner),
        );
        Some((color, label))
    }

    pub(crate) fn name_tag_color(&self, definitions: &TagDefinitions) -> Option<ColorRange> {
        definitions.property_owner_color(self.declaration.as_deref()?, &self.property.name)
    }

    pub(crate) fn value_tag_colors(&self, doc: &Document, value: &str) -> Vec<ColorRange> {
        let definitions = &doc.tag_definitions;
        let single = match &self.contents {
            Contents::Tag(id) => definitions.tag_color(id).map(|color| (value.len(), color)),
            Contents::ChildDefault(..) | Contents::TagField(..) | Contents::Definition(..)
                if let Some(id) = self.tag_value() =>
            {
                definitions.tag_color(id).map(|color| (value.len(), color))
            }
            Contents::AllowedType(id, _) => {
                definitions.tag_color(id).map(|color| (value.len(), color))
            }
            Contents::List(Items::Tags | Items::DeclaredTags(..), ids)
            | Contents::FixedChoices(_, ValueType::Tag, ids) => {
                let marked = self.declaration.as_deref() == Some("system.root.tags");
                return list_colors(
                    value,
                    ids.iter().map(|id| {
                        let label = if marked || definitions.declaration_marker(id) == '@' {
                            definitions.declaration_label(id)
                        } else {
                            id.clone()
                        };
                        (label, definitions.tag_color(id))
                    }),
                );
            }
            Contents::Children(_)
            | Contents::FixedChoices(..)
            | Contents::Node(_)
            | Contents::List(Items::Children(_), _)
            | Contents::ChildDefault(..)
            | Contents::DeclaredChild(..)
            | Contents::TagExpression(_)
            | Contents::TagField(..)
            | Contents::Definition(..)
            | Contents::PropertyName(_)
            | Contents::Action(..)
            | Contents::Argument(..)
            | Contents::Fields(_)
            | Contents::ValueType(..)
            | Contents::InheritedActions(_)
            | Contents::ActionEnabled { .. }
            | Contents::NodePath
            | Contents::LiteralText
            | Contents::ValueField(_)
            | Contents::Scalar
            | Contents::LocalValue(..)
            | Contents::SuppliedEmpty => None,
        };
        single
            .map(|(end, color)| (0..end, color))
            .into_iter()
            .collect()
    }
}

fn list_colors(
    value: &str,
    entries: impl Iterator<Item = (String, Option<Rgb>)>,
) -> Vec<ColorRange> {
    let mut result = Vec::new();
    let Some(mut rest) = value
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
    else {
        return result;
    };
    for (index, (label, color)) in entries.enumerate() {
        if index != 0 {
            let Some(after) = rest.strip_prefix(", ") else {
                return Vec::new();
            };
            rest = after;
        }
        let start = value.len() - 1 - rest.len();
        let Some(after) = rest.strip_prefix(&label) else {
            return Vec::new();
        };
        if let Some(color) = color {
            result.push((start..start + label.len(), color));
        }
        rest = after;
    }
    if rest.is_empty() { result } else { Vec::new() }
}
