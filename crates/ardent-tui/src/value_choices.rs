//! Finite choices for a typed property edit or creation field.

use std::io;
use std::sync::Arc;

use ardent_core::actions::DraftProperty;
use ardent_core::tags::{PropertyDefinition, TagDefinitions, ValueType};
use ardent_core::view::FieldValue;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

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

#[derive(PartialEq)]
enum CreateRow {
    Disabled,
    Hidden,
    Visible,
}

pub(crate) struct ValueChoices {
    pub(crate) kind: ValueType,
    values: Vec<String>,
    matches: Vec<usize>,
    selected: Option<usize>,
    prefix: String,
    create_row: CreateRow,
}

impl crate::Document {
    pub(crate) fn resolve_edit_definition(
        &self,
        mut definition: PropertyDefinition,
    ) -> io::Result<PropertyDefinition> {
        if definition.kind().map(ValueType::choice_kind) == Some(ValueType::Tag)
            && definition.allowed_values.is_none()
            && let Some(load) = &self.tag_choices
        {
            definition.allowed_values = Some(load()?.into_iter().map(FieldValue::Text).collect());
            return Ok(definition);
        }
        Ok(self.tag_definitions.resolve_member_choices(definition))
    }

    pub(crate) fn edit_value_choices(
        &self,
        kind: ValueType,
        allowed: Option<&[FieldValue]>,
        required: bool,
        current: &str,
    ) -> io::Result<Option<ValueChoices>> {
        if kind == ValueType::Tag
            && allowed.is_none()
            && let Some(load) = &self.tag_choices
        {
            return Ok(Some(ValueChoices::from_values(kind, load()?, current)));
        }
        Ok(ValueChoices::new(
            kind,
            allowed,
            required,
            &self.tag_definitions,
            current,
        ))
    }
}

impl ValueChoices {
    pub(crate) fn for_creation_field(
        field: &DraftProperty,
        definitions: &TagDefinitions,
        current: &str,
    ) -> Option<Self> {
        if field.value_type.item_type().is_some() {
            return None;
        }
        Self::new(
            field.value_type,
            field.allowed_values.as_deref(),
            field.required,
            definitions,
            current,
        )
    }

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
        Some(Self::from_values(kind, values, current))
    }

    pub fn from_values(kind: ValueType, values: Vec<String>, current: &str) -> Self {
        let numeric_key = |text: &str| kind.parse(text).and_then(|v| kind.choice_key(&v));
        let selected = values
            .iter()
            .position(|v| v == current)
            .or_else(|| {
                if kind != ValueType::Number {
                    return None;
                }
                let key = numeric_key(current)?;
                values
                    .iter()
                    .position(|v| numeric_key(v).as_ref() == Some(&key))
            })
            .unwrap_or_default();
        Self {
            kind,
            matches: (0..values.len()).collect(),
            values,
            selected: Some(selected),
            prefix: String::new(),
            create_row: CreateRow::Disabled,
        }
    }

    pub fn values(&self) -> &[String] {
        &self.values
    }

    pub fn suggestions(&self) -> impl ExactSizeIterator<Item = &str> {
        self.matches
            .iter()
            .map(|&index| self.values[index].as_str())
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn selected_value_index(&self) -> Option<usize> {
        let index = self
            .selected?
            .checked_sub(usize::from(self.creation_name().is_some()))?;
        self.matches.get(index).copied()
    }

    pub fn offer_creation(&mut self, valid: bool) {
        self.create_row = if valid {
            CreateRow::Visible
        } else {
            CreateRow::Hidden
        };
    }

    pub fn creation_name(&self) -> Option<&str> {
        (self.create_row == CreateRow::Visible)
            .then(|| self.prefix.strip_prefix('#').unwrap_or(&self.prefix))
    }

    pub fn empty_message(&self) -> &'static str {
        if !self.prefix.is_empty() {
            "No matches"
        } else if self.create_row != CreateRow::Disabled {
            "Type a name to create"
        } else {
            "No allowed values"
        }
    }

    pub fn selected_creation(&self) -> Option<&str> {
        self.creation_name().filter(|_| self.selected == Some(0))
    }

    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// Keep a typed search field independent of the suggestion it highlights.
    pub fn set_query(&mut self, text: &str) {
        self.prefix.clear();
        self.prefix.push_str(text);
        self.filter();
        if text.is_empty() {
            self.selected = None;
        }
    }

    pub fn field_label(&self) -> String {
        if self.prefix.is_empty() {
            self.value().map_or_else(String::new, |value| {
                crate::render::dropdown::value_label(self.kind, value)
            })
        } else {
            crate::render::printable(&self.prefix)
        }
    }

    pub fn allow_clear(&mut self, current: &str) {
        if !self.values.is_empty() && !self.values.iter().any(String::is_empty) {
            self.matches.push(self.values.len());
            self.values.push(String::new());
            if current.is_empty() {
                self.selected = Some(self.values.len() - 1);
            }
        }
    }

    pub fn value(&self) -> Option<&str> {
        self.selected_value_index()
            .map(|index| self.values[index].as_str())
    }

    pub fn value_for<'a>(&'a self, original: &'a str) -> Option<&'a str> {
        let selected = self.value()?;
        if self.kind == ValueType::Number {
            let key = |value: &str| {
                self.kind
                    .parse(value)
                    .and_then(|v| self.kind.choice_key(&v))
            };
            if key(original).is_some_and(|original| key(selected).as_ref() == Some(&original)) {
                return Some(original);
            }
        }
        Some(selected)
    }

    pub fn navigate(&mut self, key: KeyCode) -> bool {
        let last =
            (self.matches.len() + usize::from(self.creation_name().is_some())).saturating_sub(1);
        match key {
            KeyCode::Up => {
                self.selected = Some(self.selected.unwrap_or_default().saturating_sub(1))
            }
            KeyCode::Down => {
                self.selected = Some(self.selected.map_or(0, |row| (row + 1).min(last)))
            }
            KeyCode::Home => self.selected = Some(0),
            KeyCode::End => self.selected = Some(last),
            KeyCode::Char(c) if !c.is_control() => {
                self.prefix.push(c);
                self.filter();
            }
            KeyCode::Backspace => {
                self.prefix.pop();
                self.filter();
            }
            _ => return false,
        }
        true
    }

    fn filter(&mut self) {
        let prefix = match self.kind {
            ValueType::Tag => self.prefix.strip_prefix('#').unwrap_or(&self.prefix),
            ValueType::Property => self.prefix.strip_prefix(['#', '⁘']).unwrap_or(&self.prefix),
            _ => &self.prefix,
        };
        self.matches.clear();
        self.matches
            .extend(self.values.iter().enumerate().filter_map(|(index, value)| {
                let matches = if self.kind == ValueType::Property {
                    let id = value.trim_start_matches(['#', '⁘']);
                    id.starts_with(prefix)
                        || id
                            .rsplit_once('.')
                            .is_some_and(|(_, name)| name.starts_with(prefix))
                } else {
                    value.starts_with(prefix)
                };
                matches.then_some(index)
            }));
        self.selected = Some(0);
    }
}

pub(crate) fn navigation_key(event: KeyEvent) -> Option<KeyCode> {
    match (event.modifiers, event.code) {
        (KeyModifiers::CONTROL, KeyCode::Char('j')) => Some(KeyCode::Down),
        (KeyModifiers::CONTROL, KeyCode::Char('k')) => Some(KeyCode::Up),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unrestricted_tag_picker_loads_other_packages_on_demand() -> io::Result<()> {
        let mut doc = crate::tests::editing_document("")?;
        doc.tag_choices = Some(Arc::new(|| Ok(vec!["other.field".into()])));
        let choices = doc
            .edit_value_choices(ValueType::Tag, None, true, "")?
            .expect("tag choices");
        assert_eq!(choices.values(), &["other.field"]);
        for kind in [ValueType::Tag, ValueType::TagList] {
            let definition = doc.resolve_edit_definition(PropertyDefinition::new(kind, false))?;
            assert_eq!(
                definition.allowed_values,
                Some(vec![FieldValue::Text("other.field".into())])
            );
        }
        doc.tag_choices = Some(Arc::new(|| Err(io::Error::other("catalog unavailable"))));
        assert!(
            doc.edit_value_choices(ValueType::Tag, None, true, "")
                .is_err()
        );
        assert!(
            doc.edit_value_choices(ValueType::Boolean, None, true, "")?
                .is_some()
        );
        let fixed = [FieldValue::Text("root".into())];
        let choices = doc
            .edit_value_choices(ValueType::Tag, Some(&fixed), true, "")?
            .expect("fixed choices");
        assert_eq!(choices.values(), &["root"]);
        Ok(())
    }

    #[test]
    fn explicit_choices_override_type_defaults_even_when_empty() {
        let tags = TagDefinitions::default();
        let create = |allowed| {
            ValueChoices::new(ValueType::Boolean, allowed, false, &tags, "true")
                .expect("Boolean options")
        };
        let choices = create(None);
        assert_eq!(
            (choices.values(), choices.selected()),
            (&[String::from("false"), String::from("true")][..], Some(1))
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

    #[test]
    fn filter_full_tag_ids_and_reach_every_match() {
        let tags: Vec<_> = (0..12)
            .map(|i| format!("markdown.checkbox{i:02}"))
            .collect();
        for prefix in ["markdown.ch", "#markdown.ch"] {
            let mut menu = ValueChoices::from_values(ValueType::Tag, tags.clone(), "");
            for c in prefix.chars() {
                assert!(menu.navigate(KeyCode::Char(c)));
            }
            assert_eq!(menu.suggestions().len(), 12);
            assert_eq!(menu.field_label(), prefix);
            menu.navigate(KeyCode::End);
            assert_eq!(menu.value(), Some("markdown.checkbox11"));
            for c in ['j', 'k'] {
                menu.navigate(KeyCode::Char(c));
                assert_eq!(menu.value(), None);
                menu.navigate(KeyCode::Backspace);
                assert_eq!(menu.value(), Some("markdown.checkbox00"));
            }
        }
        let menu = ValueChoices::from_values(ValueType::Tag, tags, "");
        assert_eq!(menu.field_label(), "#markdown.checkbox00");
    }

    #[test]
    fn preselects_the_equivalent_number_with_either_signed_zero_spelling() {
        for (current, choice) in [("-0", "0"), ("0", "-0")] {
            let picker = ValueChoices::from_values(
                ValueType::Number,
                vec!["2".into(), choice.into()],
                current,
            );
            assert_eq!(picker.value(), Some(choice));
            assert_eq!(picker.value_for(current), Some(current));
        }
    }
}
