//! Finite choices for a typed property edit or creation field.

use std::io;
use std::sync::Arc;

use ardent_core::tags::{PropertyDefinition, TagDefinitions, ValueType};
use ardent_core::view::FieldValue;
use crossterm::event::KeyCode;

type LoadReferences = dyn Fn(&PropertyDefinition) -> io::Result<Vec<FieldValue>> + Send + Sync;

type LoadUses =
    dyn Fn(&crate::EditTarget) -> io::Result<ardent_core::properties::ChoiceUses> + Send + Sync;

type LoadInheritance = dyn Fn(&crate::EditTarget) -> io::Result<ardent_core::properties::InheritanceEffects>
    + Send
    + Sync;

#[derive(Clone)]
pub struct PropertyUses {
    uses: Arc<LoadUses>,
    inheritance: Arc<LoadInheritance>,
}

impl PropertyUses {
    pub fn new(
        uses: impl Fn(&crate::EditTarget) -> io::Result<ardent_core::properties::ChoiceUses>
        + Send
        + Sync
        + 'static,
        inheritance: impl Fn(
            &crate::EditTarget,
        ) -> io::Result<ardent_core::properties::InheritanceEffects>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            uses: Arc::new(uses),
            inheritance: Arc::new(inheritance),
        }
    }

    pub(crate) fn load(
        &self,
        target: &crate::EditTarget,
    ) -> io::Result<ardent_core::properties::ChoiceUses> {
        (self.uses)(target)
    }

    pub(crate) fn inheritance(
        &self,
        target: &crate::EditTarget,
    ) -> io::Result<ardent_core::properties::InheritanceEffects> {
        (self.inheritance)(target)
    }
}

impl Default for PropertyUses {
    fn default() -> Self {
        Self::new(|_| Ok(Default::default()), |_| Ok(Default::default()))
    }
}

/// Supplies the eligible targets for a reference property in the current document snapshot.
#[derive(Clone)]
pub struct ReferenceChoices(Arc<LoadReferences>);

impl ReferenceChoices {
    pub fn new(
        load: impl Fn(&PropertyDefinition) -> io::Result<Vec<FieldValue>> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(load))
    }

    pub(crate) fn load(&self, definition: &PropertyDefinition) -> io::Result<Vec<FieldValue>> {
        (self.0)(definition)
    }
}

impl Default for ReferenceChoices {
    fn default() -> Self {
        Self::new(|_| Ok(Vec::new()))
    }
}

pub(crate) struct ValueChoices {
    values: Vec<String>,
    selected: usize,
}

impl ValueChoices {
    pub fn new(
        kind: ValueType,
        allowed: Option<&[FieldValue]>,
        required: bool,
        definitions: &TagDefinitions,
        current: &str,
    ) -> Option<Self> {
        let values = match (allowed, kind) {
            (Some(values), _) => values
                .iter()
                .filter_map(|value| kind.display(value))
                .filter(|value| !required || !value.is_empty())
                .collect(),
            (None, ValueType::Boolean) => vec!["false".into(), "true".into()],
            (None, ValueType::TypeReference) => ValueType::TYPE_NAMES
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            (None, ValueType::Tag) => definitions.tag_names().map(str::to_owned).collect(),
            _ => return None,
        };
        Some(Self::from_values(values, current))
    }

    pub fn from_values(values: Vec<String>, current: &str) -> Self {
        let selected = values.iter().position(|v| v == current).unwrap_or_default();
        Self { values, selected }
    }

    pub fn at(values: Vec<String>, selected: usize) -> Self {
        let selected = selected.min(values.len().saturating_sub(1));
        Self { values, selected }
    }

    pub fn options(&self) -> (&[String], usize) {
        (&self.values, self.selected)
    }

    pub fn allow_clear(&mut self, current: &str) {
        if !self.values.is_empty() && !self.values.iter().any(String::is_empty) {
            self.values.push(String::new());
            if current.is_empty() {
                self.selected = self.values.len() - 1;
            }
        }
    }

    pub fn value(&self) -> Option<&str> {
        self.values.get(self.selected).map(String::as_str)
    }

    pub fn navigate(&mut self, key: KeyCode) -> bool {
        self.selected = match key {
            KeyCode::Up | KeyCode::Char('k') => self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                (self.selected + 1).min(self.values.len().saturating_sub(1))
            }
            KeyCode::Home => 0,
            KeyCode::End => self.values.len().saturating_sub(1),
            _ => return false,
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_choices_override_type_defaults_even_when_empty() {
        let tags = TagDefinitions::default();
        let create = |allowed| {
            ValueChoices::new(ValueType::Boolean, allowed, false, &tags, "true")
                .expect("Boolean options")
        };
        let choices = create(None);
        assert_eq!(
            choices.options(),
            (&[String::from("false"), String::from("true")][..], 1)
        );
        assert_eq!(
            create(Some(&[FieldValue::Flag(false)])).value(),
            Some("false")
        );
        let mut empty = create(Some(&[]));
        empty.allow_clear("");
        empty.navigate(KeyCode::Down);
        assert_eq!(empty.value(), None);
        assert!(ValueChoices::new(ValueType::String, None, false, &tags, "").is_none());
    }
}
