//! Finite choices for a typed property edit or creation field.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;

use ardent_core::actions::DraftProperty;
use ardent_core::tags::{PropertyDefinition, TagDefinitions, ValueType};
use ardent_core::view::FieldValue;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Matcher, Utf32Str};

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
        let uses = self.uses.clone();
        let target = target.clone();
        crate::terminal::lookup(move || uses(&target))
    }

    pub(crate) fn inheritance(
        &self,
        target: &crate::EditTarget,
    ) -> io::Result<ardent_core::properties::InheritanceEffects> {
        let inheritance = self.inheritance.clone();
        let target = target.clone();
        crate::terminal::lookup(move || inheritance(&target))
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
        let load = self.0.clone();
        let definition = definition.clone();
        crate::terminal::lookup(move || load(&definition))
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
    declaration_markers: BTreeMap<String, char>,
    matches: Vec<(usize, u32)>,
    matcher: Option<Matcher>,
    selected: Option<usize>,
    query: String,
    create_row: CreateRow,
}

fn load_tags(load: &Arc<crate::TagChoices>) -> io::Result<TagDefinitions> {
    let load = load.clone();
    crate::terminal::lookup(move || load())
}

impl crate::Document {
    pub(crate) fn resolve_edit_definition(
        &self,
        definition: PropertyDefinition,
    ) -> io::Result<PropertyDefinition> {
        if definition.kind().map(ValueType::choice_kind) == Some(ValueType::Tag)
            && definition.choices.allowed().is_none()
            && let Some(load) = &self.tag_choices
        {
            return Ok(load_tags(load)?.resolve_member_choices(definition));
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
        let catalog = match (kind, allowed, &self.tag_choices) {
            (ValueType::Tag, None, Some(load)) => Some(load_tags(load)?),
            (ValueType::Tag, Some(options), Some(load)) if options.iter().any(|value|
                matches!(value, FieldValue::Text(id) if !id.is_empty() && !self.tag_definitions.contains_tag(id))
            ) => load_tags(load).ok(),
            _ => None,
        };
        Ok(ValueChoices::new(
            kind,
            allowed,
            required,
            catalog.as_ref().unwrap_or(&self.tag_definitions),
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
                .copied()
                .chain(definitions.plugin_types())
                .map(str::to_owned)
                .collect(),
            (None, ValueType::Tag) => definitions.tag_names().map(str::to_owned).collect(),
            _ => return None,
        };
        Some(Self::from_values(kind, values, current).with_declarations(definitions))
    }

    pub fn from_values(kind: ValueType, values: Vec<String>, current: &str) -> Self {
        let selected = values
            .iter()
            .position(|v| v == current)
            .or_else(|| {
                let key = equivalent_choice_key(kind, current)?;
                values
                    .iter()
                    .position(|v| equivalent_choice_key(kind, v).as_ref() == Some(&key))
            })
            .unwrap_or_default();
        Self {
            kind,
            matches: (0..values.len()).map(|index| (index, 0)).collect(),
            matcher: None,
            declaration_markers: BTreeMap::new(),
            values,
            selected: Some(selected),
            query: String::new(),
            create_row: CreateRow::Disabled,
        }
    }

    pub fn with_declarations(mut self, definitions: &TagDefinitions) -> Self {
        if self.kind == ValueType::Tag {
            for id in &self.values {
                let marker = definitions.declaration_marker(id);
                if marker != '#' {
                    self.declaration_markers.insert(id.clone(), marker);
                }
            }
        }
        self
    }

    pub fn value_label(&self, value: &str) -> String {
        let label = crate::render::dropdown::label(value);
        if self.kind == ValueType::Tag && !value.is_empty() {
            let marker = self.declaration_markers.get(value).copied().unwrap_or('#');
            format!("{marker}{label}")
        } else {
            label
        }
    }

    pub fn values(&self) -> &[String] {
        &self.values
    }

    pub fn suggestions(&self) -> impl ExactSizeIterator<Item = &str> {
        self.matches
            .iter()
            .map(|&(index, _)| self.values[index].as_str())
    }

    pub(crate) fn matching_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.matches.iter().map(|&(index, _)| index)
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub(crate) fn select_value(&mut self, value: &str) {
        let row = self.suggestions().position(|candidate| candidate == value);
        if let Some(row) = row {
            self.selected = Some(row + usize::from(self.creation_name().is_some()));
        }
    }

    pub fn selected_value_index(&self) -> Option<usize> {
        let index = self
            .selected?
            .checked_sub(usize::from(self.creation_name().is_some()))?;
        self.matches.get(index).map(|&(value_index, _)| value_index)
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
            .then(|| self.query.strip_prefix('#').unwrap_or(&self.query))
    }

    pub fn empty_message(&self) -> &'static str {
        if !self.query.is_empty() {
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

    pub fn query(&self) -> &str {
        &self.query
    }

    /// Keep a typed search field independent of the suggestion it highlights.
    pub fn set_query(&mut self, text: &str) {
        self.query.clear();
        self.query.push_str(text);
        self.filter();
        if text.is_empty() {
            self.selected = None;
        }
    }

    pub fn field_label(&self) -> String {
        if self.query.is_empty() {
            self.value()
                .map_or_else(String::new, |value| self.value_label(value))
        } else {
            crate::render::printable(&self.query)
        }
    }

    pub fn allow_clear(&mut self, current: &str) {
        if !self.values.is_empty() && !self.values.iter().any(String::is_empty) {
            self.matches.push((self.values.len(), 0));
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
        if equivalent_choice_key(self.kind, original)
            .is_some_and(|key| equivalent_choice_key(self.kind, selected).as_ref() == Some(&key))
        {
            return Some(original);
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
                self.query.push(c);
                self.filter();
            }
            KeyCode::Backspace => {
                self.query.pop();
                self.filter();
            }
            _ => return false,
        }
        true
    }

    fn filter(&mut self) {
        let query = match self.kind {
            ValueType::Tag => self.query.strip_prefix(['#', '@']).unwrap_or(&self.query),
            ValueType::Property => self
                .query
                .strip_prefix(['#', '⁘', '@'])
                .unwrap_or(&self.query),
            _ => &self.query,
        };
        let pattern = Pattern::new(
            query,
            CaseMatching::Ignore,
            Normalization::Smart,
            AtomKind::Fuzzy,
        );
        self.matches.clear();
        if pattern.atoms.is_empty() {
            self.matches
                .extend((0..self.values.len()).map(|index| (index, 0)));
        } else {
            let matcher = self.matcher.get_or_insert_with(Matcher::default);
            let mut buffer = Vec::new();
            for (index, value) in self.values.iter().enumerate() {
                let name = if self.kind == ValueType::Property {
                    value.trim_start_matches(['#', '⁘', '@'])
                } else {
                    value
                };
                if let Some(score) = pattern.score(Utf32Str::new(name, &mut buffer), matcher) {
                    self.matches.push((index, score));
                }
            }
            self.matches.sort_by_key(|&(_, score)| Reverse(score));
        }
        self.selected = Some(0);
    }
}

fn equivalent_choice_key(kind: ValueType, text: &str) -> Option<String> {
    match kind {
        ValueType::Number | ValueType::Range => kind.choice_key(&kind.parse(text)?),
        _ => None,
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
        doc.tag_choices = Some(Arc::new(|| {
            Ok(ardent_core::config::Config::from_yaml(
                "schema: 1\ntag-definitions: {custom: {base: system.action}}\n",
            )
            .map_err(io::Error::other)?
            .tag_definitions)
        }));
        let mut choices = doc
            .edit_value_choices(ValueType::Tag, None, true, "")?
            .expect("tag choices");
        assert!(choices.values().contains(&"custom".into()));
        choices.set_query("@custom");
        assert_eq!(choices.value(), Some("custom"));
        assert_eq!(choices.value_label("custom"), "@custom");
        for kind in [ValueType::Tag, ValueType::TagList] {
            let definition = doc.resolve_edit_definition(PropertyDefinition::new(kind, false))?;
            assert!(
                definition
                    .choices
                    .allowed()
                    .is_some_and(|values| values.contains(&FieldValue::Text("custom".into())))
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
            for (c, expected) in [('j', None), ('k', Some("markdown.checkbox00"))] {
                menu.navigate(KeyCode::Char(c));
                assert_eq!(menu.value(), expected);
                menu.navigate(KeyCode::Backspace);
                assert_eq!(menu.value(), Some("markdown.checkbox00"));
            }
        }
        let menu = ValueChoices::from_values(ValueType::Tag, tags, "");
        assert_eq!(menu.field_label(), "#markdown.checkbox00");
    }

    #[test]
    fn fuzzy_search_ranks_qualified_names_and_keeps_stored_values() {
        let values = ["system.property", "review", "system.root"].map(String::from);
        let mut menu = ValueChoices::from_values(ValueType::Tag, values.to_vec(), "");
        for query in ["sys ro", "#SYS RO", "syro"] {
            menu.set_query(query);
            assert_eq!(menu.value(), Some("system.root"), "{query}");
        }
        menu.set_query("sys nowhere");
        assert_eq!(menu.suggestions().len(), 0);
        menu.set_query("");
        assert_eq!(menu.suggestions().collect::<Vec<_>>(), values);

        let mut props =
            ValueChoices::from_values(ValueType::Property, vec!["⁘system.root.name".into()], "");
        props.set_query("#sys na");
        assert_eq!(props.value(), Some("⁘system.root.name"));
        let mut mixed =
            ValueChoices::from_values(ValueType::Property, vec!["@qa.combined".into()], "");
        mixed.set_query("@qa.combined");
        assert_eq!(mixed.value(), Some("@qa.combined"));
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
