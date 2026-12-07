//! A list draft keeps each saved item's original position through edits and removals.

use std::io;

use super::{Document, Draft, EditKind, Mode, Page, PropertyCursor, ValueChoices};
use ardent_core::config::PropertyEditor;
use ardent_core::properties::EditTarget;
use ardent_core::tags::ValueType;
use ardent_core::view::FieldValue;
use crossterm::event::KeyCode;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ItemEdit {
    Append,
    Replace(usize),
    Remove(usize),
}

impl Page {
    pub(super) fn list_item_draft(
        &self,
        target: &EditTarget,
        preset: PropertyEditor,
        edit: ItemEdit,
    ) -> io::Result<Draft> {
        let mut draft = self.property_draft(target, preset, None)?;
        match edit {
            ItemEdit::Append => draft.begin_list_item(&self.document, preset, None),
            ItemEdit::Replace(index) => draft.begin_list_item(&self.document, preset, Some(index)),
            ItemEdit::Remove(index) => draft
                .list
                .as_mut()
                .ok_or("Missing list.".to_owned())
                .and_then(|list| list.remove_item(index)),
        }
        .map_err(io::Error::other)?;
        Ok(draft)
    }
}

pub(super) struct ListDraft {
    kind: ValueType,
    items: Vec<(Option<usize>, FieldValue)>,
    editing: Option<usize>,
    unique: bool,
}

impl ListDraft {
    pub(super) fn new(kind: ValueType, original: Vec<FieldValue>) -> Result<Self, String> {
        let items = original
            .into_iter()
            .enumerate()
            .map(|(index, value)| (Some(index), value));
        Self::from_items(kind, items)
    }

    pub(super) fn ordinary(kind: ValueType, original: Vec<FieldValue>) -> Result<Self, String> {
        let mut list = Self::new(kind, original)?;
        list.unique = false;
        Ok(list)
    }

    fn from_items(
        kind: ValueType,
        items: impl Iterator<Item = (Option<usize>, FieldValue)>,
    ) -> Result<Self, String> {
        let items: Vec<_> = items.collect();
        if let Some(position) = items
            .iter()
            .position(|(_, value)| kind.display(value).is_none())
        {
            return Err(format!(
                "List item {} is not a valid {}.",
                position + 1,
                kind.type_name()
            ));
        }
        Ok(Self {
            kind,
            items,
            editing: None,
            unique: true,
        })
    }

    pub(super) fn editing_item(&self) -> bool {
        self.editing.is_some()
    }

    pub(super) fn items(&self) -> &[(Option<usize>, FieldValue)] {
        &self.items
    }

    pub(super) fn rows(&self) -> impl Iterator<Item = String> + '_ {
        self.items
            .iter()
            .filter_map(|(_, value)| self.kind.display(value))
    }

    pub(super) fn begin_item(&mut self, position: Option<usize>) -> Result<String, String> {
        let index = position.unwrap_or(self.items.len());
        let text = match position {
            Some(i) => self
                .items
                .get(i)
                .and_then(|(_, v)| self.kind.display(v))
                .ok_or("The selected item is no longer available.")?,
            None => String::new(),
        };
        self.editing = Some(index);
        Ok(text)
    }

    pub(super) fn remove_item(&mut self, index: usize) -> Result<(), String> {
        if index >= self.items.len() {
            return Err("The selected item is no longer available.".into());
        }
        self.items.remove(index);
        Ok(())
    }

    pub(super) fn accept_item(&mut self, text: &str) -> Result<(), String> {
        let index = self.editing.ok_or("Select a list item to edit.")?;
        let value = self.kind.parse(text).ok_or_else(|| {
            format!(
                "Item {} must be a valid {}.",
                index + 1,
                self.kind.type_name()
            )
        })?;
        let key = self.kind.choice_key(&value);
        if self.unique
            && self
                .items
                .iter()
                .enumerate()
                .any(|(i, (_, other))| i != index && self.kind.choice_key(other) == key)
        {
            return Err(format!("Item {} is already in the list.", index + 1));
        }
        if let Some((_, original)) = self.items.get_mut(index) {
            if self.kind.choice_key(original) != key {
                *original = value;
            }
        } else {
            self.items.push((None, value));
        }
        Ok(())
    }
}

const REMOVE_REFERENCE: &str = "Remove this occurrence";

impl Draft {
    pub(super) fn begin_list_item(
        &mut self,
        doc: &Document,
        preset: PropertyEditor,
        position: Option<usize>,
    ) -> Result<(), String> {
        let text = self
            .list
            .as_mut()
            .ok_or("Missing list.")?
            .begin_item(position)?;
        self.choices = match &self.target.kind {
            EditKind::FixedChoices { member, .. } => {
                let mut definition = member.property_definition();
                definition.allowed_values = None;
                let kind = definition.kind().ok_or("Unknown list type.")?.choice_kind();
                let references = (kind == ValueType::Reference)
                    .then(|| doc.reference_choices.load(&definition))
                    .transpose()
                    .map_err(|e| e.to_string())?;
                ValueChoices::new(
                    kind,
                    references.as_deref(),
                    false,
                    &doc.tag_definitions,
                    &text,
                )
            }
            EditKind::AssignedTags { .. } => Some(ValueChoices::from_values(
                ValueType::Tag,
                doc.tag_definitions
                    .assignable_tags()
                    .map(str::to_owned)
                    .collect(),
                &text,
            )),
            _ => self
                .ordinary_item_choices(doc, &text)
                .map_err(|e| e.to_string())?,
        };
        (self.mode, self.caret) = Mode::for_field(preset, &text);
        self.text = text;
        Ok(())
    }

    fn confirm_list_item(&mut self, doc: &Document) -> Result<bool, String> {
        let list = self.list.as_mut().ok_or("Missing list.")?;
        if let Some((origin, _)) = &self.replacement {
            let value = self
                .choices
                .as_ref()
                .and_then(ValueChoices::value)
                .ok_or("Choose a replacement.")?;
            let index = list
                .rows()
                .position(|row| row == value)
                .ok_or("Choose a remaining value.")?;
            if let EditKind::FixedChoices {
                changes: Some(changes),
                ..
            } = &mut self.target.kind
            {
                changes.replacements.insert(*origin, index);
            }
            list.editing = None;
            self.choices = None;
            self.replacement = None;
        } else if list.editing_item() {
            let text = match &self.choices {
                Some(choices) => choices.value().ok_or("No eligible value.")?,
                None => &self.text,
            };
            if self.reference_repair.is_some() && text == REMOVE_REFERENCE {
                list.remove_item(list.editing.ok_or("Select a reference to remove.")?)?;
                list.editing = None;
            } else {
                list.accept_item(text)?;
            }
        }
        self.reference_repair = None;
        if let Some(definition) = self.ordinary_list.as_ref()
            && list.kind == ValueType::Reference
            && let Some(eligible) = &definition.allowed_values
            && let Some(index) = list
                .items
                .iter()
                .position(|(_, value)| !eligible.contains(value))
        {
            let stale = list.begin_item(Some(index))?;
            let mut options: Vec<_> = eligible
                .iter()
                .filter_map(|v| list.kind.display(v))
                .collect();
            if !definition.required || list.items.len() > 1 {
                options.push(REMOVE_REFERENCE.into());
            }
            self.reference_repair = Some(format!(
                "Unavailable reference at item {}: {stale}",
                index + 1
            ));
            self.choices = Some(ValueChoices::from_values(list.kind, options, ""));
            return Ok(false);
        }
        self.prepare_list_save(doc)
    }
}

impl PropertyCursor {
    pub(super) fn list_key(&mut self, document: &Document, key: KeyCode) -> bool {
        let Some(draft) = self
            .draft
            .as_mut()
            .filter(|draft| draft.list.is_some() && !draft.saving())
        else {
            return false;
        };
        match key {
            KeyCode::Enter => match draft.confirm_list_item(document) {
                Ok(ready) => {
                    self.error = None;
                    !ready
                }
                Err(error) => {
                    self.error = Some(error);
                    true
                }
            },
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> FieldValue {
        FieldValue::Text(value.into())
    }

    #[test]
    fn repairing_stale_references_preserves_positions_and_waits_for_every_occurrence()
    -> io::Result<()> {
        use ardent_core::tags::PropertyDefinition;

        let doc = crate::tests::editing_document("")?;
        let target = doc.edits.values().next().expect("editable fixture");
        let mut draft = Draft::new(target, PropertyEditor::Standard, None);
        let mut definition = PropertyDefinition::new(ValueType::ReferenceList.type_name(), false);
        definition.required = true;
        let old = text("@[old.md]");
        let kept = text("@[kept.md]");
        let new = text("@[new.md]");
        definition.allowed_values = Some(vec![new.clone(), kept.clone()]);
        draft.ordinary_list = Some(definition);
        draft.list = Some(
            ListDraft::ordinary(
                ValueType::Reference,
                vec![old.clone(), kept, old.clone(), old],
            )
            .map_err(io::Error::other)?,
        );
        draft
            .begin_list_item(&doc, PropertyEditor::Standard, Some(2))
            .map_err(io::Error::other)?;
        assert!(!draft.confirm_list_item(&doc).map_err(io::Error::other)?);
        assert!(
            draft
                .preview_status()
                .is_some_and(|s| s.contains("item 1: @[old.md]"))
        );
        assert!(draft.ordinary_list_value().is_err());
        let choices = draft.choices.as_mut().expect("repair options");
        choices.navigate(KeyCode::End);
        assert_eq!(choices.value(), Some(REMOVE_REFERENCE));
        assert!(!draft.confirm_list_item(&doc).map_err(io::Error::other)?);
        assert!(
            draft
                .preview_status()
                .is_some_and(|s| s.contains("item 3: @[old.md]"))
        );
        assert!(draft.confirm_list_item(&doc).map_err(io::Error::other)?);
        assert_eq!(
            draft.ordinary_list_value().as_deref(),
            Ok(r#"["@[kept.md]","@[new.md]","@[new.md]"]"#)
        );
        Ok(())
    }

    #[test]
    fn editing_preserves_original_indices_and_literal_strings() -> Result<(), String> {
        let mut draft = ListDraft::new(ValueType::String, vec![text("first"), text("old, label")])?;
        draft.remove_item(0)?;
        assert_eq!(draft.begin_item(Some(0))?, "old, label");
        draft.accept_item("new, label")?;
        draft.begin_item(None)?;
        draft.accept_item("@[text]")?;
        assert_eq!(
            draft.items(),
            &[(Some(1), text("new, label")), (None, text("@[text]"))]
        );
        draft.accept_item("corrected")?;
        assert_eq!(draft.items()[1], (None, text("corrected")));
        Ok(())
    }

    #[test]
    fn a_list_item_editor_keeps_its_inclusive_integer_bounds() -> Result<(), String> {
        let kind = ValueType::IntegerList;
        let item = kind
            .with_setting(kind.setting_fields()[1], "3")?
            .item_type()
            .ok_or("missing item type")?;
        let mut list = ListDraft::ordinary(item, vec![])?;
        list.begin_item(None)?;
        assert_eq!(
            list.accept_item("4").expect_err("outside the range"),
            "Item 1 must be a valid Integer."
        );
        list.accept_item("3")?;
        assert_eq!(list.items(), &[(None, FieldValue::Integer(3))]);
        Ok(())
    }

    #[test]
    fn invalid_and_duplicate_items_preserve_the_draft_for_retry() -> Result<(), String> {
        let mut draft = ListDraft::new(ValueType::Integer, Vec::new())?;
        draft.begin_item(None)?;
        assert!(draft.accept_item("abc").is_err());
        assert!(draft.items().is_empty());
        draft.accept_item("1")?;
        draft.begin_item(None)?;
        assert!(draft.accept_item("01").is_err());
        assert!(draft.editing_item());

        Ok(())
    }

    #[test]
    fn unchanged_numeric_value_retains_its_variant_and_last_removal_empties_the_list()
    -> Result<(), String> {
        let mut draft = ListDraft::new(ValueType::Number, vec![FieldValue::Number(1.0)])?;
        draft.begin_item(Some(0))?;
        draft.accept_item("1")?;
        assert_eq!(draft.items(), &[(Some(0), FieldValue::Number(1.0))]);
        draft.remove_item(0)?;

        assert!(draft.items().is_empty());
        Ok(())
    }

    #[test]
    fn zero_spellings_cannot_be_appended_as_separate_choices() -> Result<(), String> {
        let mut draft = ListDraft::new(ValueType::Number, vec![FieldValue::Integer(0)])?;
        draft.begin_item(None)?;
        assert!(draft.accept_item("-0.0").is_err());
        assert_eq!(draft.items(), &[(Some(0), FieldValue::Integer(0))]);
        Ok(())
    }
}
