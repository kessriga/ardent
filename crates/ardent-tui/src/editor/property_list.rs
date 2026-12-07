use std::io;

use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::{PropertyDefinition, ValueType};

use super::{Document, Draft, ListDraft, Page, ValueChoices};

impl Page {
    pub(super) fn ordinary_list(
        &self,
        target: &EditTarget,
    ) -> io::Result<Option<(ListDraft, PropertyDefinition)>> {
        if !matches!(
            &target.kind,
            EditKind::TagField { .. }
                | EditKind::Tag { .. }
                | EditKind::UnsetTag { .. }
                | EditKind::ChildDefault { .. }
        ) {
            return Ok(None);
        }
        let Some((key, fallback)) = self.choice_declaration(target) else {
            return Ok(None);
        };
        let doc = &self.document;
        let Some(definition) = doc
            .definition(&key)
            .or_else(|| fallback.map(|kind| PropertyDefinition::new(kind.type_name(), false)))
        else {
            return Ok(None);
        };
        let Some(list_kind) = definition.kind() else {
            return Ok(None);
        };
        let Some(item_kind) = list_kind.item_type() else {
            return Ok(None);
        };
        let mut definition = doc.tag_definitions.resolve_member_choices(definition);
        if item_kind == ValueType::Reference {
            definition.allowed_values = Some(doc.reference_choices.load(&definition)?);
        }
        let items = if target.original.is_empty() {
            Vec::new()
        } else {
            list_kind
                .list_parse(&target.original)
                .and_then(|value| list_kind.list_items(&value))
                .ok_or_else(|| io::Error::other(format!("{key} has an invalid list value.")))?
        };
        let draft = ListDraft::ordinary(item_kind, items).map_err(io::Error::other)?;
        Ok(Some((draft, definition)))
    }
}

impl Draft {
    pub(super) fn ordinary_item_choices(
        &self,
        doc: &Document,
        text: &str,
    ) -> io::Result<Option<ValueChoices>> {
        let definition = self
            .ordinary_list
            .as_ref()
            .ok_or_else(|| io::Error::other("Missing list declaration."))?;
        let kind = definition
            .kind()
            .and_then(ValueType::item_type)
            .ok_or_else(|| io::Error::other("Unknown list item type."))?;
        Ok(ValueChoices::new(
            kind,
            definition.allowed_values.as_deref(),
            false,
            &doc.tag_definitions,
            text,
        ))
    }

    pub(super) fn ordinary_list_value(&self) -> Result<String, String> {
        let definition = self
            .ordinary_list
            .as_ref()
            .ok_or("Missing list declaration.")?;
        let list = self.list.as_ref().ok_or("List editor closed.")?;
        if definition.required && list.items().is_empty() {
            return Err("This property requires at least one item.".into());
        }
        let kind = definition.kind().ok_or("Unknown list type.")?;
        let text = kind
            .collect_list(list.items().iter().map(|(_, item)| item.clone()))
            .and_then(|value| kind.list_display(&value))
            .ok_or("Invalid list item type.")?;
        definition
            .parse(&text)
            .ok_or("The list contains an ineligible item.")?;
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use ardent_core::config::PropertyEditor;
    use ardent_core::view::FieldValue;

    use super::*;
    use crate::tests::editing_document;

    #[test]
    fn save_preserves_repeated_items_and_checks_required_and_allowed_items() -> io::Result<()> {
        let doc = editing_document("")?;
        let target = doc.edits.values().next().expect("editable fixture");
        let mut draft = Draft::new(target, PropertyEditor::Standard, None);
        let mut definition = PropertyDefinition::new(ValueType::StringList.type_name(), false);
        definition.required = true;
        let pair = FieldValue::Text("one,two".into());
        let blank = FieldValue::Text(String::new());
        definition.allowed_values = Some(vec![blank.clone(), pair.clone()]);
        draft.ordinary_list = Some(definition);

        draft.list =
            Some(ListDraft::ordinary(ValueType::String, vec![]).map_err(io::Error::other)?);
        assert!(draft.ordinary_list_value().is_err());
        draft.list = Some(
            ListDraft::ordinary(ValueType::String, vec![pair.clone(), blank, pair])
                .map_err(io::Error::other)?,
        );
        assert_eq!(
            draft.ordinary_list_value().as_deref(),
            Ok(r#"["one,two","","one,two"]"#)
        );
        draft.list = Some(
            ListDraft::ordinary(ValueType::String, vec![FieldValue::Text("excluded".into())])
                .map_err(io::Error::other)?,
        );
        assert!(draft.ordinary_list_value().is_err());
        Ok(())
    }
}
