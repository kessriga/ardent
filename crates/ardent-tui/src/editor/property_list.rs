use std::io;

use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::{PropertyDefinition, ValueType};

use super::{Document, Draft, ListDraft, Page, ValueChoices};

impl Page {
    pub(super) fn ordinary_list(
        &self,
        target: &EditTarget,
    ) -> io::Result<Option<(ListDraft, PropertyDefinition)>> {
        if !target.kind.is_ordinary_list_writer() {
            return Ok(None);
        }
        let Some((key, fallback)) = self.choice_declaration(target) else {
            return Ok(None);
        };
        let doc = &self.document;
        let Some(definition) = doc
            .definition(&key)
            .or_else(|| fallback.map(|kind| PropertyDefinition::new(kind, false)))
        else {
            return Ok(None);
        };
        let Some(list_kind) = definition.kind() else {
            return Ok(None);
        };
        let Some(item_kind) = list_kind.item_type() else {
            return Ok(None);
        };
        let mut definition = doc.resolve_edit_definition(definition)?;
        definition.required |= self.required_for_edit(target, &key);
        if item_kind == ValueType::Reference {
            definition
                .choices
                .resolve(doc.reference_choices.load(&definition)?);
        }
        let items = if matches!(
            target.kind,
            EditKind::Tag { .. } | EditKind::UnsetTag { .. } | EditKind::TagField { .. }
        ) && !matches!(
            doc.tag_definitions.formula(&definition),
            Some("replace(this)") | None
        ) {
            target
                .kind
                .local_input()
                .and_then(|value| list_kind.list_items(&value))
                .unwrap_or_default()
        } else if target.original.is_empty() {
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
        doc.edit_value_choices(kind, definition.choices.allowed(), false, text)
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
    use ardent_core::properties::EditKind;
    use ardent_core::view::FieldValue;

    use super::*;
    use crate::tests::editing_document;

    #[test]
    fn copied_host_lists_open_and_save_through_the_local_item_editor() -> io::Result<()> {
        for (kind, initial, added, expected) in [
            (
                ValueType::ActionList,
                r#"["@set-property"]"#,
                "@add-property",
                r#"["@set-property","@add-property"]"#,
            ),
            (
                ValueType::ArgumentList,
                r#"["property"]"#,
                "value",
                r#"["property","value"]"#,
            ),
            (
                ValueType::NodeList,
                r#"["old"]"#,
                "next",
                r#"["old","next"]"#,
            ),
            (
                ValueType::ValueList,
                r#"[true,42]"#,
                r#""a,b""#,
                r#"[true,42,"a,b"]"#,
            ),
        ] {
            let mut doc = editing_document(initial)?;
            let key = "@self:abc.items";
            doc.property_definitions
                .insert(key.into(), PropertyDefinition::new(kind.type_name(), false));
            let target = doc.edits.get_mut(&(1, 2)).expect("local field");
            target.field = "@self.items".into();
            target.kind = EditKind::Tag {
                declaration: kind,
                original: kind.parse(initial).expect("valid saved list"),
            };
            let target = target.clone();
            let page = Page::new(doc)?;
            let mut draft = page.property_draft(&target, PropertyEditor::Standard)?;
            let list = draft.list.as_mut().expect("item editor");
            list.begin_item(None).map_err(io::Error::other)?;
            list.accept_item(added).map_err(io::Error::other)?;
            assert_eq!(draft.ordinary_list_value().as_deref(), Ok(expected));
        }
        Ok(())
    }

    #[test]
    fn union_appends_only_to_the_receivers_items() -> io::Result<()> {
        let shown = r#"["a","b","c"]"#;
        let mut doc = editing_document(shown)?;
        let mut def = PropertyDefinition::new(ValueType::StringList, false);
        def.formula = ardent_core::tags::FormulaSetting::Expression("union(this)".into());
        doc.property_definitions.insert("review.labels".into(), def);
        let target = doc.edits.get_mut(&(1, 2)).expect("fixture");
        target.field = "review.labels".into();
        target.kind = EditKind::Tag {
            declaration: ValueType::StringList,
            original: FieldValue::Texts(vec!["b".into(), "c".into()]),
        };
        let target = target.clone();
        let page = Page::new(doc)?;
        let mut draft = page.property_draft(&target, PropertyEditor::Standard)?;
        assert_eq!(draft.ordinary_list_value().as_deref(), Ok(r#"["b","c"]"#));
        let list = draft.list.as_mut().expect("list editor");
        list.begin_item(None).map_err(io::Error::other)?;
        list.accept_item("d").map_err(io::Error::other)?;
        assert_eq!(
            draft.ordinary_list_value().as_deref(),
            Ok(r#"["b","c","d"]"#)
        );
        Ok(())
    }

    #[test]
    fn save_preserves_repeated_items_and_checks_required_and_allowed_items() -> io::Result<()> {
        let doc = editing_document("")?;
        let target = doc.edits.values().next().expect("editable fixture");
        let mut draft = Draft::new(target, PropertyEditor::Standard, None);
        let mut definition = PropertyDefinition::new(ValueType::StringList.type_name(), false);
        definition.required = true;
        let pair = FieldValue::Text("one,two".into());
        let blank = FieldValue::Text(String::new());
        definition
            .choices
            .resolve(vec![blank.clone(), pair.clone()]);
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
