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
    originals: BTreeMap<String, (usize, Option<usize>)>,
    surviving: BTreeMap<String, Vec<usize>>,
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
            .choices
            .allowed()
            .is_some_and(|fixed| fixed != baseline)
        {
            return Err("The original fixed choices have changed.".into());
        }
        let groups = positions(kind, baseline)?;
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
        // A single edit can repair one occurrence while other legacy duplicates await repair.
        for (key, group) in surviving.iter().filter(|(_, group)| group.len() > 1) {
            for &index in group {
                if !edited[index]
                    .0
                    .is_some_and(|origin| groups.get(key).is_some_and(|g| g.contains(&origin)))
                {
                    return Err(format!("Choice {} is a duplicate.", index + 1));
                }
            }
        }
        for (&origin, &replacement) in replacements {
            let item = baseline.get(origin).ok_or("Unknown removed choice.")?;
            let key = spelling(kind, item)?;
            let group = &groups[&key];
            if group[0] != origin
                || surviving.contains_key(&key)
                || (group.len() == 1 && destinations[origin].is_some())
            {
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
        }
        let originals = groups
            .into_iter()
            .map(|(key, group)| {
                let origin = group[0];
                // Saved uses identify a value, so a duplicate's origin cannot identify which use to rename.
                let destination = if group.len() == 1 {
                    destinations[origin]
                } else {
                    None
                }
                .or_else(|| surviving.get(&key).map(|indices| indices[0]))
                .or_else(|| replacements.get(&origin).copied());
                (key, (origin, destination))
            })
            .collect();
        let values = choices
            .iter()
            .cloned()
            .map(DeclarationValue::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let mut updated = original.clone();
        match &mut updated {
            MemberDefinition::Type(_) if values.is_empty() => {}
            MemberDefinition::Type(_) => updated = MemberDefinition::draft(declared, Some(values)),
            MemberDefinition::Detailed { allowed_values, .. } => *allowed_values = Some(values),
        }
        if let Some(value) = updated.explicit_default() {
            let property = updated.property_definition();
            if declared
                .display(&value.value())
                .and_then(|text| property.parse(&text))
                .is_none()
            {
                return Err("The choices exclude the explicit property default.".into());
            }
        }
        Ok(Self {
            updated,
            choices,
            kind,
            required: definition.required && declared.item_type().is_none(),
            originals,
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
        } else if let Some(&(origin, destination)) = self.originals.get(&key) {
            match destination {
                Some(index)
                    if self
                        .surviving
                        .get(&key)
                        .is_some_and(|indices| indices.contains(&index)) =>
                {
                    saved
                }
                Some(index) => &self.choices[index],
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
    kind.choice_key(value)
        .ok_or_else(|| format!("Expected a permitted {} choice.", kind.type_name()))
}

fn positions(
    kind: ValueType,
    items: &[FieldValue],
) -> Result<BTreeMap<String, Vec<usize>>, String> {
    let mut positions = BTreeMap::<_, Vec<usize>>::new();
    for (index, item) in items.iter().enumerate() {
        positions
            .entry(spelling(kind, item)?)
            .or_default()
            .push(index);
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
        MemberDefinition::draft(ValueType::String, Some(options))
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
    fn legacy_duplicate_choices_can_be_repaired_without_reassigning_their_values()
    -> Result<(), String> {
        use FieldValue::{Integer, Number};
        let baseline = [
            Integer(1),
            Number(1.0),
            Number(-0.0),
            Integer(0),
            Integer(2),
        ];
        let options = baseline
            .iter()
            .cloned()
            .map(DeclarationValue::try_from)
            .collect::<Result<_, _>>()?;
        let original = MemberDefinition::draft(ValueType::Number, Some(options));
        let decide = |edited: &[(Option<usize>, FieldValue)],
                      replacements: BTreeMap<usize, usize>| {
            ChoiceEdit::new(&original, &baseline, edited, &replacements)
        };

        // One edit repairs the ones. The duplicate zeros are still attached to their own origins.
        let mut edited: Vec<_> = baseline
            .iter()
            .cloned()
            .enumerate()
            .map(|(i, v)| (Some(i), v))
            .collect();
        edited[0].1 = Integer(3);
        let plan = decide(&edited, BTreeMap::new())?;
        for saved in &baseline {
            assert_eq!(plan.remap(saved), Ok(saved.clone()));
        }

        edited.remove(0);
        let plan = decide(&edited, BTreeMap::new())?;
        assert_eq!(plan.remap(&Integer(1)), Ok(Integer(1)));
        assert_eq!(plan.remap(&Number(1.0)), Ok(Number(1.0)));
        edited.push((None, Number(0.0)));
        assert!(decide(&edited, BTreeMap::new()).is_err());

        let edited = [
            (Some(0), Integer(3)),
            (Some(1), Integer(4)),
            (Some(4), Integer(2)),
        ];
        let plan = decide(&edited, BTreeMap::new())?;
        assert_eq!(
            plan.remap(&Number(1.0)),
            Err(ChoiceRemapError::ReplacementRequired(0))
        );
        let plan = decide(&edited, BTreeMap::from([(0, 1)]))?;
        assert_eq!(plan.remap(&Integer(1)), Ok(Integer(4)));
        assert_eq!(plan.remap(&Number(1.0)), Ok(Integer(4)));
        let clear = decide(&[], BTreeMap::new())?;
        for saved in &baseline {
            assert_eq!(clear.remap(saved), Ok(saved.clone()));
        }
        Ok(())
    }

    #[test]
    fn numeric_choice_keys_match_numeric_membership_and_keep_distinct_large_integers()
    -> Result<(), String> {
        use FieldValue::{Integer, Number, Unsigned};
        let kind = ValueType::Number;
        let values = [
            Number(-0.0),
            Integer(0),
            Unsigned(1),
            Number(1.0),
            Integer(2),
        ];
        assert_eq!(
            kind.distinct_choices(&values)?,
            [Number(-0.0), Unsigned(1), Integer(2)]
        );
        assert_eq!(
            kind.parse_allowed("-0.0", Some(&[Integer(0)])),
            Some(Integer(0))
        );
        let large = 1u64 << 63;
        let rounded_decimal = 9_223_372_036_854_776_000u64;
        let float = Number(large as f64);
        assert_eq!(kind.choice_key(&float), kind.choice_key(&Unsigned(large)));
        assert_ne!(
            kind.choice_key(&float),
            kind.choice_key(&Unsigned(rounded_decimal))
        );
        assert_eq!(
            kind.parse_allowed(&large.to_string(), Some(std::slice::from_ref(&float))),
            Some(float.clone())
        );
        assert!(
            kind.parse_allowed(&rounded_decimal.to_string(), Some(&[float]))
                .is_none()
        );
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
