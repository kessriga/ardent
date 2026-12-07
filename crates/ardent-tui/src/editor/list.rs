//! A list draft keeps each saved item's original position through edits and removals.

use std::collections::BTreeSet;

use super::{Document, EditKind, PropertyCursor, ValueChoices};
use ardent_core::tags::ValueType;
use ardent_core::view::FieldValue;
use crossterm::event::KeyCode;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ListCommand {
    Stay,
    EditItem(String),
    Save,
    Cancel,
}

pub(super) struct ListDraft {
    kind: ValueType,
    items: Vec<(Option<usize>, FieldValue)>,
    selected: usize,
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

    pub(super) fn from_suggestions(
        kind: ValueType,
        values: Vec<FieldValue>,
    ) -> Result<Self, String> {
        let mut seen = BTreeSet::new();
        let mut draft = Self::from_items(kind, values.into_iter().map(|value| (None, value)))?;
        draft
            .items
            .retain(|(_, value)| seen.insert(kind.display(value)));
        Ok(draft)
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
                "List item {} is not a valid {kind:?}.",
                position + 1
            ));
        }
        Ok(Self {
            kind,
            items,
            selected: 0,
            editing: None,
            unique: true,
        })
    }

    pub(super) fn selected(&self) -> usize {
        self.selected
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

    pub(super) fn key(&mut self, key: KeyCode) -> ListCommand {
        if key == KeyCode::Esc {
            return ListCommand::Cancel;
        }
        if self.editing.is_some() {
            return ListCommand::Stay;
        }
        let last = self.items.len().saturating_sub(1);
        match key {
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.selected = (self.selected + 1).min(last),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = last,
            KeyCode::Char('a') => {
                self.editing = Some(self.items.len());
                return ListCommand::EditItem(String::new());
            }
            KeyCode::Char('e') => {
                if let Some((_, value)) = self.items.get(self.selected)
                    && let Some(text) = self.kind.display(value)
                {
                    self.editing = Some(self.selected);
                    return ListCommand::EditItem(text);
                }
            }
            KeyCode::Delete | KeyCode::Char('d') if !self.items.is_empty() => {
                self.items.remove(self.selected);
                self.selected = self.selected.min(self.items.len().saturating_sub(1));
            }
            KeyCode::Enter => return ListCommand::Save,
            _ => {}
        }
        ListCommand::Stay
    }

    pub(super) fn accept_item(&mut self, text: &str) -> Result<(), String> {
        let index = self.editing.ok_or("Select a list item to edit.")?;
        let value = self
            .kind
            .parse(text)
            .ok_or_else(|| format!("Item {} must be a valid {:?}.", index + 1, self.kind))?;
        let spelling = self.kind.display(&value);
        if self.unique
            && self.items.iter().enumerate().any(|(i, (_, other))| {
                i != index && (*other == value || self.kind.display(other) == spelling)
            })
        {
            return Err(format!("Item {} is already in the list.", index + 1));
        }
        if let Some((_, original)) = self.items.get_mut(index) {
            if self.kind.display(original) != spelling {
                *original = value;
            }
        } else {
            self.items.push((None, value));
        }
        self.selected = index;
        self.editing = None;
        Ok(())
    }
}

impl PropertyCursor {
    pub(super) fn list_key(&mut self, document: &Document, key: KeyCode) -> bool {
        let Some(draft) = &mut self.draft else {
            return false;
        };
        if !draft.saving()
            && let Some(list) = &mut draft.list
        {
            if key == KeyCode::Esc {
                self.draft = None;
                self.error = None;
                return true;
            }
            if let Some((origin, _)) = &draft.replacement {
                if key == KeyCode::Enter {
                    if let Some(value) = draft.choices.as_ref().and_then(ValueChoices::value)
                        && let Some(index) = list.rows().position(|row| row == value)
                        && let EditKind::FixedChoices {
                            changes: Some(changes),
                            ..
                        } = &mut draft.target.kind
                    {
                        changes.replacements.insert(*origin, index);
                        draft.replacement = None;
                    } else {
                        return true;
                    }
                } else {
                    if let Some(choices) = &mut draft.choices {
                        choices.navigate(key);
                    }
                    return true;
                }
            }
            if !list.editing_item() {
                match list.key(key) {
                    ListCommand::Save => match draft.prepare_list_save(document) {
                        Ok(true) => {}
                        result => {
                            self.error = result.err();
                            return true;
                        }
                    },
                    ListCommand::EditItem(text) => {
                        let options = if draft.ordinary_list.is_some() {
                            match draft.ordinary_item_choices(document, &text) {
                                Ok(options) => options,
                                Err(error) => {
                                    self.error = Some(error.to_string());
                                    self.draft = None;
                                    return true;
                                }
                            }
                        } else {
                            match &draft.target.kind {
                                EditKind::FixedChoices { member, .. } => {
                                    let mut def = member.property_definition();
                                    def.allowed_values = None;
                                    let references = if def.kind().map(ValueType::choice_kind)
                                        == Some(ValueType::Reference)
                                    {
                                        match document.reference_choices.load(&def) {
                                            Ok(values) => Some(values),
                                            Err(error) => {
                                                self.error = Some(error.to_string());
                                                self.draft = None;
                                                return true;
                                            }
                                        }
                                    } else {
                                        None
                                    };
                                    def.kind().map(ValueType::choice_kind).and_then(|kind| {
                                        ValueChoices::new(
                                            kind,
                                            references.as_deref(),
                                            false,
                                            &document.tag_definitions,
                                            &text,
                                        )
                                    })
                                }
                                _ => Some(ValueChoices::from_values(
                                    document
                                        .tag_definitions
                                        .assignable_tags()
                                        .map(str::to_owned)
                                        .collect(),
                                    &text,
                                )),
                            }
                        };
                        draft.choices = options;
                        draft.caret = text.len();
                        draft.text = text;
                        return true;
                    }
                    ListCommand::Stay | ListCommand::Cancel => {
                        draft.show_list();
                        return true;
                    }
                }
            } else if key == KeyCode::Enter {
                let value = match &draft.choices {
                    Some(choices) => choices.value(),
                    None => Some(draft.text.as_str()),
                };
                self.error = value
                    .ok_or_else(|| "No eligible value.".into())
                    .and_then(|value| list.accept_item(value))
                    .err();
                if self.error.is_none() {
                    draft.show_list();
                }
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> FieldValue {
        FieldValue::Text(value.into())
    }

    #[test]
    fn editing_preserves_original_indices_and_literal_strings() -> Result<(), String> {
        let mut draft = ListDraft::new(ValueType::String, vec![text("first"), text("old, label")])?;
        draft.key(KeyCode::Delete);
        assert_eq!(
            draft.key(KeyCode::Char('e')),
            ListCommand::EditItem("old, label".into())
        );
        draft.accept_item("new, label")?;
        draft.key(KeyCode::Char('a'));
        draft.accept_item("@[text]")?;
        assert_eq!(
            draft.items(),
            &[(Some(1), text("new, label")), (None, text("@[text]"))]
        );
        assert_eq!(draft.key(KeyCode::Enter), ListCommand::Save);
        Ok(())
    }

    #[test]
    fn invalid_and_duplicate_items_preserve_the_draft_for_retry() -> Result<(), String> {
        let mut draft = ListDraft::new(ValueType::Integer, Vec::new())?;
        draft.key(KeyCode::Char('a'));
        assert!(draft.accept_item("abc").is_err());
        assert!(draft.items().is_empty());
        draft.accept_item("1")?;
        draft.key(KeyCode::Char('a'));
        assert!(draft.accept_item("01").is_err());
        assert!(draft.editing_item());
        assert_eq!(draft.key(KeyCode::Esc), ListCommand::Cancel);
        Ok(())
    }

    #[test]
    fn unchanged_numeric_value_retains_its_variant_and_last_removal_empties_the_list()
    -> Result<(), String> {
        let mut draft = ListDraft::new(ValueType::Number, vec![FieldValue::Number(1.0)])?;
        draft.key(KeyCode::Char('e'));
        draft.accept_item("1")?;
        assert_eq!(draft.items(), &[(Some(0), FieldValue::Number(1.0))]);
        draft.key(KeyCode::Char('d'));
        assert_eq!(draft.selected(), 0);
        assert_eq!(draft.key(KeyCode::Enter), ListCommand::Save);
        assert!(draft.items().is_empty());
        Ok(())
    }

    #[test]
    fn suggestions_have_no_original_index_and_appear_once() -> Result<(), String> {
        let draft =
            ListDraft::from_suggestions(ValueType::String, vec![text("z"), text("a"), text("z")])?;
        assert_eq!(draft.rows().collect::<Vec<_>>(), ["z", "a"]);
        assert!(draft.items().iter().all(|(origin, _)| origin.is_none()));
        Ok(())
    }
}
