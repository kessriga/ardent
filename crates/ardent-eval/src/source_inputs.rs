use ardent_core::view::Fields;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use ardent_core::outline::Node;
use ardent_core::properties::{NodeProperties, Property};
use ardent_core::tags::{self, TagDefinitions};
use ardent_format::SourceRows;
use ardent_source as source;

/// Source values shared with computed rules and stored views. Only the canonical rows are displayed.
#[derive(Default)]
pub struct SourceInputs {
    pub fallback_content: BTreeSet<usize>,
    pub rows: Arc<NodeProperties>,
    pub declarations: Arc<BTreeMap<(usize, usize), String>>,
    pub members: Arc<BTreeMap<usize, Vec<String>>>,
}

impl From<SourceRows> for SourceInputs {
    fn from(source: SourceRows) -> Self {
        Self {
            fallback_content: BTreeSet::new(),
            rows: Arc::new(source.properties),
            declarations: Arc::new(source.declarations),
            members: Arc::new(source.members),
        }
    }
}

impl SourceInputs {
    pub fn include_source(
        &mut self,
        index: usize,
        node: &Node,
        bytes: &[u8],
        schema: &TagDefinitions,
    ) {
        let Some(range) = schema
            .written_range(node)
            .filter(|r| bytes.get(r.clone()).is_some())
        else {
            return;
        };
        self.add_field(
            index,
            node,
            tags::SOURCE_RANGE,
            format!("{}..{}", range.start, range.end),
        );
        let supplied = self
            .declarations
            .range((index, 0)..=(index, usize::MAX))
            .any(|(_, key)| key == "system.node.content");
        if !supplied
            && let Some(content) = source::content(node, bytes, schema)
            && !content.is_empty()
        {
            self.add_field(index, node, "system.node.content", content.into_owned());
            self.fallback_content.insert(index);
        }
    }

    fn add_field(&mut self, index: usize, node: &Node, key: &str, value: String) {
        let short = key.rsplit('.').next().unwrap_or(key);
        let fields = Arc::make_mut(&mut self.rows).entry(index).or_default();
        let declarations = Arc::make_mut(&mut self.declarations);
        let mut name = short;
        if let Some((row, field)) = fields.iter_mut().enumerate().find(|(_, p)| p.name == short) {
            let id = declarations
                .entry((index, row))
                .or_insert_with(|| format!("{}.{short}", node.type_tag));
            field.name.clone_from(id);
            name = key;
        }
        declarations.insert((index, fields.len()), key.into());
        fields.push(Property {
            name: name.into(),
            value,
            inline: false,
        });
    }

    /// Supply the former short name only when the bundled type projects a value for node.content.
    pub fn legacy_text(&self, index: usize, type_tag: &str) -> Option<&str> {
        tags::former_text_property(type_tag)?;
        let rows = self.rows.get(&index)?;
        if rows.iter().any(|field| field.name == "text")
            || self
                .members
                .get(&index)
                .is_some_and(|keys| keys.iter().any(|k| k.ends_with(".text")))
        {
            return None;
        }
        if self.fallback_content.contains(&index) {
            return None;
        }
        let (&(_, row), _) = self
            .declarations
            .range((index, 0)..=(index, usize::MAX))
            .find(|(_, key)| key.as_str() == "system.node.content")?;
        Some(&rows.get(row)?.value)
    }

    pub fn for_view(&self, index: usize, type_tag: &str) -> Cow<'_, [Property]> {
        let rows = self.rows.get(&index).map(Vec::as_slice).unwrap_or_default();
        let mut inputs = Cow::Borrowed(rows);
        if let Some(value) = self.legacy_text(index, type_tag) {
            inputs.to_mut().push(Property {
                name: "text".into(),
                value: value.into(),
                inline: false,
            });
        }
        inputs
    }
}

/// Validated entries are grouped by resolved node and owning view before inline rows are flattened.
#[derive(Default)]
pub struct StoredInputs {
    pub entries: BTreeMap<usize, BTreeMap<String, Vec<Fields>>>,
    pub errors: BTreeMap<String, ProviderErrors>,
}

#[derive(Default)]
pub struct ProviderErrors {
    pub file: Option<String>,
    pub entries: BTreeMap<usize, String>,
}

impl StoredInputs {
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }
    pub fn error(&self, views: Option<&[String]>, nodes: Range<usize>) -> Option<String> {
        if nodes.is_empty() {
            return None;
        }
        self.errors.iter().find_map(|(view, errors)| {
            if views.is_some_and(|names| names.binary_search(view).is_err()) {
                return None;
            }
            let error = errors.file.as_ref().or_else(|| {
                errors
                    .entries
                    .range(nodes.clone())
                    .next()
                    .map(|(_, error)| error)
            })?;
            Some(format!("stored view fields unavailable: {view}: {error}"))
        })
    }

    pub(super) fn error_at(&self, view: &str, node: usize) -> Option<String> {
        let errors = self.errors.get(view)?;
        let reason = errors.file.as_ref().or_else(|| errors.entries.get(&node))?;
        Some(format!("stored view fields unavailable: {view}: {reason}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_content_uses_source_and_supplied_content_keeps_its_value() {
        use ardent_core::outline::Outline;
        let bytes = "π - [x] Done".as_bytes();
        let mut outline = Outline::build("markdown", "notes.md", bytes, &[]);
        let node = &mut outline.nodes[0];
        node.type_tag = "markdown.checkbox".into();
        node.range = 3..bytes.len();
        for supplied in [None, Some("Done"), Some("")] {
            let mut inputs = SourceInputs::default();
            if let Some(value) = supplied {
                inputs.add_field(0, node, "system.node.content", value.into());
            }
            inputs.include_source(0, node, bytes, &TagDefinitions::default());
            let rows = inputs.for_view(0, &node.type_tag);
            let value = |name| {
                rows.iter()
                    .find(|p| p.name == name)
                    .map(|p| p.value.as_str())
            };
            assert_eq!(value("content"), Some(supplied.unwrap_or("- [x] Done")));
            assert_eq!(value("source-range"), Some("3..13"));
            assert_eq!(value("text"), supplied);
        }
        node.type_tag = tags::NODE.into();
        let mut inputs = SourceInputs::default();
        inputs.include_source(0, node, bytes, &TagDefinitions::default());
        assert!(inputs.rows.is_empty());
    }

    #[test]
    fn old_readers_see_text_without_an_extra_display_row_or_a_shadowed_field() {
        let mut source = SourceRows::default();
        source.properties.insert(
            1,
            vec![Property {
                name: "content".into(),
                value: "Hello".into(),
                inline: false,
            }],
        );
        source
            .declarations
            .insert((1, 0), "system.node.content".into());
        let mut inputs = SourceInputs::from(source);
        assert_eq!(
            inputs
                .for_view(1, "markdown.paragraph")
                .iter()
                .map(|p| (p.name.as_str(), p.value.as_str()))
                .collect::<Vec<_>>(),
            [("content", "Hello"), ("text", "Hello")]
        );
        assert_eq!(inputs.rows[&1].len(), 1);
        assert!(inputs.legacy_text(1, "markdown.heading").is_none());
        assert!(inputs.legacy_text(1, "other.paragraph").is_none());
        Arc::make_mut(&mut inputs.declarations).insert((1, 0), "markdown.paragraph.content".into());
        assert!(inputs.legacy_text(1, "markdown.paragraph").is_none());
        Arc::make_mut(&mut inputs.declarations).insert((1, 0), "system.node.content".into());
        Arc::make_mut(&mut inputs.members).insert(1, vec!["markdown.custom.text".into()]);
        assert!(inputs.legacy_text(1, "markdown.paragraph").is_none());
    }
}
