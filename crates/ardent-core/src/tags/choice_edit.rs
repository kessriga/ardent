//! Validate a fixed-choice draft and apply its changes to individual saved values.

use std::collections::BTreeMap;

use super::{DeclarationValue, MemberDefinition, ValueType};
use crate::view::FieldValue;

#[derive(Debug, PartialEq, Eq)]
pub enum ChoiceRemapError {
    /// The caller can count uses of this baseline item and offer a replacement.
    ReplacementRequired(usize),
    Invalid(String),
}

#[derive(Clone, Debug)]
pub struct ChoiceEdit {
    updated: MemberDefinition,
    choices: Vec<FieldValue>,
    kind: ValueType,
    required: bool,
    originals: BTreeMap<String, usize>,
    destinations: Vec<Option<usize>>,
    surviving: BTreeMap<String, usize>,
}

impl ChoiceEdit {
    /// Baseline items come from the original fixed choices or the saved values of an unrestricted
    /// declaration. An edited item's origin refers to that baseline. A replacement maps a removed
    /// baseline item to the index of its replacement in the final list.
    pub fn new(
        original: &MemberDefinition,
        baseline: &[FieldValue],
        edited: &[(Option<usize>, FieldValue)],
        replacements: &BTreeMap<usize, usize>,
    ) -> Result<Self, String> {
        let definition = original.property_definition();
        let declared = original.settings().0;
        let kind = declared.choice_kind();
        if definition
            .allowed_values
            .as_ref()
            .is_some_and(|fixed| fixed != baseline)
        {
            return Err("The original fixed choices have changed.".into());
        }
        let originals = positions(kind, baseline)?;
        let choices: Vec<_> = edited.iter().map(|(_, value)| value.clone()).collect();
        let surviving = positions(kind, &choices)?;
        let mut destinations = vec![None; baseline.len()];
        for (index, (origin, _)) in edited.iter().enumerate() {
            if let Some(origin) = origin {
                let slot = destinations
                    .get_mut(*origin)
                    .ok_or("Unknown original choice.")?;
                if slot.replace(index).is_some() {
                    return Err("An original choice occurs more than once in the draft.".into());
                }
            }
        }
        for (&origin, &replacement) in replacements {
            let slot = destinations
                .get_mut(origin)
                .ok_or("Unknown removed choice.")?;
            if slot.is_some() || surviving.contains_key(&spelling(kind, &baseline[origin])?) {
                return Err("A surviving choice cannot have a removal replacement.".into());
            }
            let value = choices
                .get(replacement)
                .ok_or("Unknown replacement choice.")?;
            if definition.required
                && declared.item_type().is_none()
                && kind.display(value).is_some_and(|text| text.is_empty())
            {
                return Err("A required property cannot use an empty replacement.".into());
            }
            *slot = Some(replacement);
        }
        let values = choices
            .iter()
            .cloned()
            .map(DeclarationValue::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let mut updated = original.clone();
        match &mut updated {
            MemberDefinition::Type(_) if values.is_empty() => {}
            MemberDefinition::Type(_) => {
                updated = MemberDefinition::draft(declared, Some(values), None)
            }
            MemberDefinition::Detailed { allowed_values, .. } => *allowed_values = Some(values),
        }
        Ok(Self {
            updated,
            choices,
            kind,
            required: definition.required && declared.item_type().is_none(),
            originals,
            destinations,
            surviving,
        })
    }

    pub fn updated(&self) -> &MemberDefinition {
        &self.updated
    }

    pub fn choices(&self) -> &[FieldValue] {
        &self.choices
    }

    /// Resolve directly from the saved value in the original snapshot, exactly once.
    pub fn remap(&self, saved: &FieldValue) -> Result<FieldValue, ChoiceRemapError> {
        let key = spelling(self.kind, saved).map_err(ChoiceRemapError::Invalid)?;
        let result = if self.choices.is_empty() {
            saved
        } else if let Some(&origin) = self.originals.get(&key) {
            match self.destinations[origin] {
                Some(index) if self.surviving.get(&key) == Some(&index) => saved,
                Some(index) => &self.choices[index],
                None if self.surviving.contains_key(&key) => saved,
                None => return Err(ChoiceRemapError::ReplacementRequired(origin)),
            }
        } else if self.surviving.contains_key(&key) {
            saved
        } else {
            return Err(ChoiceRemapError::Invalid(format!(
                "Saved value {key:?} is absent from the draft baseline."
            )));
        };
        if self.required && matches!(result, FieldValue::Text(value) if value.is_empty()) {
            return Err(ChoiceRemapError::Invalid(
                "A required property cannot hold an empty value.".into(),
            ));
        }
        Ok(result.clone())
    }
}

fn spelling(kind: ValueType, value: &FieldValue) -> Result<String, String> {
    if kind == ValueType::Number && matches!(value, FieldValue::Number(v) if *v == 0.0) {
        return Ok("0".into());
    }
    kind.display(value)
        .ok_or_else(|| format!("Expected a {kind:?} choice."))
}

fn positions(kind: ValueType, items: &[FieldValue]) -> Result<BTreeMap<String, usize>, String> {
    let mut positions = BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        let key = spelling(kind, item)?;
        if positions.insert(key, index).is_some() {
            return Err(format!("Choice {} is a duplicate.", index + 1));
        }
    }
    Ok(positions)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> FieldValue {
        FieldValue::Text(value.into())
    }

    fn member(items: &[&str]) -> MemberDefinition {
        let options = items
            .iter()
            .map(|s| DeclarationValue::Text((*s).into()))
            .collect();
        MemberDefinition::draft(ValueType::String, Some(options), None)
    }

    #[test]
    fn swaps_once_and_keeps_declaration_metadata() -> Result<(), String> {
        let mut original = member(&["old, label", "@[literal]"]);
        if let MemberDefinition::Detailed {
            description,
            inline,
            ..
        } = &mut original
        {
            *description = Some("Keep me.".into());
            *inline = true;
        }
        let baseline = [text("old, label"), text("@[literal]")];
        let edited = [
            (Some(0), baseline[1].clone()),
            (Some(1), baseline[0].clone()),
        ];
        let edit = ChoiceEdit::new(&original, &baseline, &edited, &BTreeMap::new())?;
        assert_eq!(edit.remap(&baseline[0]), Ok(baseline[1].clone()));
        assert_eq!(edit.remap(&baseline[1]), Ok(baseline[0].clone()));
        assert_eq!(edit.choices(), &[baseline[1].clone(), baseline[0].clone()]);
        let updated = edit.updated().property_definition();
        assert_eq!(updated.description.as_deref(), Some("Keep me."));
        assert!(updated.inline);
        Ok(())
    }

    #[test]
    fn missing_replacement_matters_only_for_an_excluded_use() -> Result<(), String> {
        let baseline = [text("a"), text("b")];
        let original = member(&["a", "b"]);
        let edited = [(Some(1), text("b"))];
        let edit = ChoiceEdit::new(&original, &baseline, &edited, &BTreeMap::new())?;
        assert_eq!(edit.remap(&text("b")), Ok(text("b")));
        assert_eq!(
            edit.remap(&text("a")),
            Err(ChoiceRemapError::ReplacementRequired(0))
        );
        let edit = ChoiceEdit::new(&original, &baseline, &edited, &BTreeMap::from([(0, 0)]))?;
        assert_eq!(edit.remap(&text("a")), Ok(text("b")));
        let edit = ChoiceEdit::new(&original, &baseline, &[], &BTreeMap::new())?;
        assert_eq!(edit.remap(&text("a")), Ok(text("a")));
        assert_eq!(edit.remap(&text("b")), Ok(text("b")));
        Ok(())
    }

    #[test]
    fn accepts_empty_string_options_but_required_values_cannot_be_empty() -> Result<(), String> {
        let baseline = [text("a")];
        let edited = [(Some(0), text(""))];
        let mut original = member(&["a"]);
        let edit = ChoiceEdit::new(&original, &baseline, &edited, &BTreeMap::new())?;
        assert_eq!(edit.remap(&text("a")), Ok(text("")));
        if let MemberDefinition::Detailed { required, .. } = &mut original {
            *required = true;
        }
        let edit = ChoiceEdit::new(&original, &baseline, &edited, &BTreeMap::new())?;
        assert!(matches!(
            edit.remap(&text("a")),
            Err(ChoiceRemapError::Invalid(_))
        ));
        Ok(())
    }

    #[test]
    fn rejects_wrong_types_duplicate_identities_and_stale_baselines() {
        let baseline = [text("a")];
        let original = member(&["a"]);
        let invalid = |edited: &[(Option<usize>, FieldValue)]| {
            ChoiceEdit::new(&original, &baseline, edited, &BTreeMap::new()).is_err()
        };
        assert!(invalid(&[(Some(1), text("a"))]));
        assert!(invalid(&[(Some(0), FieldValue::Flag(true))]));
        assert!(invalid(&[(Some(0), text("a")), (Some(0), text("b"))]));
        assert!(invalid(&[(Some(0), text("a")), (None, text("a"))]));
        assert!(ChoiceEdit::new(&original, &[], &[], &BTreeMap::new()).is_err());
    }
}
