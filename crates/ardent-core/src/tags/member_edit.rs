//! Editing authored settings on a project or node-local property declaration.
use super::{DeclarationError, DeclarationValue, DefaultError, MemberDefinition, TagDefinitions};
use crate::properties::DeclarationField;

impl MemberDefinition {
    /// The authored declaration setting as editor text, before resolving contextual choices or visibility.
    pub fn local_declaration_value(&self, field: DeclarationField) -> Option<String> {
        use DeclarationField::*;
        match (field, self) {
            (ValueTypeSetting { owner, setting }, member)
                if owner == member.settings().0.unconfigured() =>
            {
                member.declared_type().setting_value(setting)
            }
            (PropertyDefault, member) => member
                .settings()
                .0
                .display(&member.explicit_default()?.value()),
            (PropertyDescription, Self::Detailed { description, .. }) => description.clone(),
            (
                PropertyShowWhenEmpty,
                Self::Detailed {
                    show_when_empty, ..
                },
            ) => show_when_empty.map(|v| v.to_string()),
            (PropertyFormula, Self::Detailed { formula, .. }) => formula.local().map(str::to_owned),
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
            if field == DeclarationField::PropertyFormula {
                definitions
                    .formula(&self.property_definition())
                    .unwrap_or_default()
                    .into()
            } else if field == DeclarationField::PropertyShowWhenEmpty {
                definitions
                    .show_when_empty(definitions.property_base(Some(self.settings().0)))
                    .to_string()
            } else {
                String::new()
            }
        })
    }

    pub fn clear_formula(&mut self) {
        if let Self::Type(kind) = self {
            *self = Self::detailed((*kind).into(), None);
        }
        if let Self::Detailed { formula, .. } = self {
            *formula = super::FormulaSetting::Cleared;
        }
    }

    pub fn restore_formula(&mut self) -> Result<(), String> {
        if let Self::Detailed { formula, .. } = self
            && formula.local().is_some()
        {
            *formula = super::FormulaSetting::Inherit;
            return Ok(());
        }
        Err("No local formula to restore".into())
    }

    pub fn clear_default(&mut self) {
        if let Self::Detailed { default, .. } = self {
            *default = None;
        }
    }

    pub fn own_empty_description(&mut self) {
        if let Self::Type(kind) = self {
            *self = Self::detailed((*kind).into(), None);
        }
        if let Self::Detailed { description, .. } = self {
            *description = Some(String::new());
        }
    }

    /// Edit a setting in place, retaining a shorthand declaration when the draft matches its default.
    pub fn set_declaration_field(
        &mut self,
        key: &str,
        field: DeclarationField,
        draft: &str,
    ) -> Result<(), DeclarationError> {
        use DeclarationField::*;
        match self {
            Self::Type(kind) => {
                let mut detailed = Self::detailed((*kind).into(), None);
                detailed.set_declaration_field(key, field, draft)?;
                if self.local_declaration_value(field) != detailed.local_declaration_value(field) {
                    *self = detailed;
                }
            }
            Self::Detailed {
                kind,
                default,
                required,
                inline,
                formula,
                show_when_empty,
                description,
                ..
            } => match field {
                ValueTypeSetting { owner, setting } if owner == kind.kind().unconfigured() => {
                    *kind = kind.with_setting(setting, draft)?
                }
                PropertyDefault => {
                    let value = kind
                        .kind()
                        .parse(draft)
                        .ok_or_else(|| DefaultError::Draft {
                            key: key.into(),
                            kind: kind.kind().to_string(),
                            draft: draft.into(),
                        })?;
                    *default = Some(DeclarationValue::try_from(value)?);
                }
                PropertyRequired => *required = field.parse_boolean(draft)?,
                PropertyFormula => {
                    if draft.trim().is_empty() {
                        return Err(format!("{key}: expected a formula").into());
                    }
                    *formula = super::FormulaSetting::Expression(draft.into());
                    self.property_definition()
                        .validate_formula(key, Some(draft))?;
                }
                PropertyInline => *inline = field.parse_boolean(draft)?,
                PropertyShowWhenEmpty => {
                    *show_when_empty = (!draft.is_empty())
                        .then(|| field.parse_boolean(draft))
                        .transpose()?
                }
                PropertyDescription => *description = (!draft.is_empty()).then(|| draft.to_owned()),
                _ => return Err(format!("{} is unavailable on this property", field.name()).into()),
            },
        }
        Ok(())
    }
}
