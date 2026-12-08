use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use ardent_core::properties::{NodeProperties, Property};
use ardent_core::tags;
use ardent_format::SourceRows;

/// Source values shared with computed rules and stored views. Only the canonical rows are displayed.
#[derive(Default)]
pub(crate) struct SourceInputs {
    pub rows: Arc<NodeProperties>,
    pub declarations: Arc<BTreeMap<(usize, usize), String>>,
    pub members: Arc<BTreeMap<usize, Vec<String>>>,
}

impl From<SourceRows> for SourceInputs {
    fn from(source: SourceRows) -> Self {
        Self {
            rows: Arc::new(source.properties),
            declarations: Arc::new(source.declarations),
            members: Arc::new(source.members),
        }
    }
}

impl SourceInputs {
    /// Supply the former short name only when the bundled type projects a value for node.content.
    pub(crate) fn legacy_text(&self, index: usize, type_tag: &str) -> Option<&str> {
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
        let (&(_, row), _) = self
            .declarations
            .range((index, 0)..=(index, usize::MAX))
            .find(|(_, key)| key.as_str() == "system.node.content")?;
        Some(&rows.get(row)?.value)
    }

    pub(super) fn for_view(&self, index: usize, type_tag: &str) -> Cow<'_, [Property]> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
