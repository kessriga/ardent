//! Editing authored settings on a project or node-local property declaration.
use std::collections::BTreeSet;

use super::{DeclarationValue, MemberDefinition, TagDefinitions, ValueType};
use crate::properties::DeclarationField;

impl MemberDefinition {
    /// The authored declaration setting as editor text, before resolving contextual choices or visibility.
    pub fn local_declaration_value(&self, field: DeclarationField) -> Option<String> {
        use DeclarationField::*;
        match (field, self) {
            (
                PropertyAllowedValues,
                Self::Detailed {
                    allowed_values: Some(values),
                    ..
                },
            ) => serde_json::to_string(values).ok(),
            (PropertyTargetTag, Self::Detailed { target_tag, .. }) => target_tag.clone(),
            (PropertyDescription, Self::Detailed { description, .. }) => description.clone(),
            (
                PropertyShowWhenEmpty,
                Self::Detailed {
                    show_when_empty, ..
                },
            ) => show_when_empty.map(|v| v.to_string()),
            (PropertyInheritValue, _) => Some(
                (!matches!(
                    self,
                    Self::Detailed {
                        inherit_value: false,
                        ..
                    }
                ))
                .to_string(),
            ),
            (PropertyRequired, _) => {
                Some(matches!(self, Self::Detailed { required: true, .. }).to_string())
            }
            (PropertyInline, _) => Some(self.settings().1.to_string()),
            _ => None,
        }
    }

    /// Initial text for editing a member on its owner, including the inherited visibility default.
    pub fn declaration_editor_value(
        &self,
        field: DeclarationField,
        definitions: &TagDefinitions,
    ) -> String {
        self.local_declaration_value(field).unwrap_or_else(|| {
            if field == DeclarationField::PropertyShowWhenEmpty {
                definitions.show_when_empty("property").to_string()
            } else {
                String::new()
            }
        })
    }

    /// Edit a setting in place, retaining a shorthand declaration when the draft matches its default.
    pub fn set_declaration_field(
        &mut self,
        field: DeclarationField,
        draft: &str,
    ) -> Result<(), String> {
        use DeclarationField::*;
        match self {
            Self::Type(kind) => {
                let mut detailed = Self::detailed(*kind, None, None);
                detailed.set_declaration_field(field, draft)?;
                if self.local_declaration_value(field) != detailed.local_declaration_value(field) {
                    *self = detailed;
                }
            }
            Self::Detailed {
                kind,
                allowed_values,
                target_tag,
                required,
                inline,
                inherit_value,
                show_when_empty,
                description,
            } => match field {
                PropertyAllowedValues => *allowed_values = parse_choices(*kind, draft)?,
                PropertyTargetTag if *kind == ValueType::Reference => {
                    *target_tag = (!draft.is_empty()).then(|| draft.to_owned())
                }
                PropertyRequired => *required = field.parse_boolean(draft)?,
                PropertyInheritValue => *inherit_value = field.parse_boolean(draft)?,
                PropertyInline => *inline = field.parse_boolean(draft)?,
                PropertyShowWhenEmpty => *show_when_empty = Some(field.parse_boolean(draft)?),
                PropertyDescription => *description = (!draft.is_empty()).then(|| draft.to_owned()),
                _ => return Err(format!("{} is unavailable on this property", field.name())),
            },
        }
        Ok(())
    }
}

fn parse_choices(kind: ValueType, draft: &str) -> Result<Option<Vec<DeclarationValue>>, String> {
    if draft.trim().is_empty() {
        return Ok(None);
    }
    let values: Vec<DeclarationValue> = serde_saphyr::from_str(draft)
        .map_err(|error| format!("allowed-values: expected a sequence of values: {error}"))?;
    let mut seen = BTreeSet::new();
    for value in &values {
        let spelling = kind
            .display(&value.value())
            .ok_or_else(|| format!("allowed-values: expected a {kind:?} value"))?;
        if !seen.insert(spelling) {
            return Err("allowed-values contains a duplicate value".into());
        }
    }
    Ok(Some(values))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_choices_round_trip_through_the_inspector_text() -> Result<(), String> {
        use DeclarationField::PropertyAllowedValues;
        for (kind, yaml, canonical) in [
            (
                ValueType::String,
                "['true', '1,2', '1']",
                r#"["true","1,2","1"]"#,
            ),
            (ValueType::Boolean, "[true, false]", "[true,false]"),
            (
                ValueType::Integer,
                "[1, 18446744073709551615]",
                "[1,18446744073709551615]",
            ),
            (ValueType::Number, "[-0.2, 1]", "[-0.2,1]"),
            (ValueType::Reference, "['@[a.md#x]']", r#"["@[a.md#x]"]"#),
        ] {
            let mut first = MemberDefinition::Type(kind);
            first.set_declaration_field(PropertyAllowedValues, yaml)?;
            let shown = first
                .local_declaration_value(PropertyAllowedValues)
                .expect("fixed choices");
            assert_eq!(shown, canonical);
            let mut second = MemberDefinition::Type(kind);
            second.set_declaration_field(PropertyAllowedValues, &shown)?;
            assert_eq!(first, second);
        }
        Ok(())
    }
}
