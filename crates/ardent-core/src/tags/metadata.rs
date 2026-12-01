//! Effective tag declarations used for outline presentation and property inspection.

use std::collections::BTreeMap;

use indexmap::IndexSet;

use super::{FormatTag, PROPERTY, ROOT, TAG, TagDefinitions};
use crate::theme::Rgb;

/// The definition inspected when a reader follows a tag value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagMetadata {
    pub bases: Vec<String>,
    pub description: Option<String>,
    pub color: Option<Rgb>,
    pub allow_custom_children: bool,
    pub allow_custom_properties: bool,
    pub show_when_empty: bool,
    pub children: Vec<String>,
    /// Qualified property declarations in base-first order.
    pub properties: Vec<String>,
}

impl TagDefinitions {
    /// Include the opened component's declarations alongside the project's resolved format bases.
    pub fn extend_format_metadata(&mut self, formats: BTreeMap<String, FormatTag>) {
        self.deferred_bases.retain(|id| !formats.contains_key(id));
        self.formats.extend(formats);
    }

    /// The visibility of an empty node of this type before per-node overrides.
    pub fn show_when_empty(&self, type_tag: &str) -> bool {
        let local = |id: &str| {
            self.extensions
                .get(id)
                .and_then(|tag| tag.show_when_empty)
                .or_else(|| self.custom.get(id).and_then(|tag| tag.show_when_empty))
                .or_else(|| self.formats.get(id).and_then(|tag| tag.show_when_empty))
        };
        if let Some(value) = local(type_tag) {
            return value;
        }
        let mut show = local(ROOT).unwrap_or(true);
        let _ = self.visit_bases(std::iter::once(type_tag), |id| {
            if let Some(value) = local(id) {
                show = value;
            }
        });
        show
    }

    /// Whether this node's own source range contains more than whitespace and its format's empty spelling.
    pub fn has_source_content(&self, type_tag: &str, source: &[u8]) -> bool {
        let Ok(text) = std::str::from_utf8(source) else {
            return true;
        };
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        let Some(spelling) = self
            .formats
            .get(type_tag)
            .and_then(|tag| tag.empty_spelling.as_deref())
        else {
            return true;
        };
        !text
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .eq(spelling.chars())
    }

    pub fn inspect_tag(&self, id: &str) -> Option<TagMetadata> {
        let bases = self.tag_bases(id)?.into_iter().map(String::from).collect();
        let mut properties = IndexSet::new();
        let mut children = IndexSet::new();
        self.visit_bases(std::iter::once(id), |owner| {
            let builtins: &[&str] = match owner {
                ROOT => &[
                    "root.type",
                    "root.tags",
                    "root.description",
                    "root.show-when-empty",
                ],
                TAG => &[
                    "tag.color",
                    "tag.allow-custom-children",
                    "tag.allow-custom-properties",
                ],
                PROPERTY => &["property.value-type", "property.visible"],
                _ => &[],
            };
            properties.extend(builtins.iter().copied().map(String::from));
            children.extend(self.declared_children(owner).cloned());
            if let Some((_, members)) = self.declaration(owner) {
                properties.extend(members.keys().map(|name| format!("{owner}.{name}")));
            }
            if let Some(extension) = self.extensions.get(owner) {
                properties.extend(
                    extension
                        .properties
                        .keys()
                        .map(|name| format!("{owner}.{name}")),
                );
            }
        })
        .ok()?;
        let (allow_custom_children, allow_custom_properties) = self
            .custom
            .get(id)
            .map(|tag| (tag.allow_custom_children, tag.allow_custom_properties))
            .or_else(|| {
                self.formats
                    .get(id)
                    .map(|tag| (tag.allow_custom_children, tag.allow_custom_properties))
            })
            .unwrap_or_default();
        Some(TagMetadata {
            bases,
            description: self.tag_description(id).map(String::from),
            color: self.custom.get(id).map(|tag| tag.color),
            allow_custom_children,
            allow_custom_properties,
            show_when_empty: self.show_when_empty(id),
            children: children.into_iter().collect(),
            properties: properties.into_iter().collect(),
        })
    }
}
