//! Editing authored settings on a project or node-local property declaration.
use super::{MemberDefinition, TagDefinitions, ValueType};
use crate::properties::DeclarationField;

impl MemberDefinition {
    /// The authored declaration setting as editor text, before resolving contextual choices or visibility.
    pub fn local_declaration_value(&self, field: DeclarationField) -> Option<String> {
        use DeclarationField::*;
        match (field, self) {
            (ValueTypeSetting { owner, setting }, member)
                if owner == member.settings().0.unconfigured() =>
            {
                member.settings().0.setting_value(setting)
            }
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
                definitions.show_when_empty("system.property").to_string()
            } else {
                String::new()
            }
        })
    }

    pub fn own_empty_description(&mut self) {
        if let Self::Type(kind) = self {
            *self = Self::detailed(*kind, None, None);
        }
        if let Self::Detailed { description, .. } = self {
            *description = Some(String::new());
        }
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
                target_tag,
                required,
                inline,
                inherit_value,
                show_when_empty,
                description,
                ..
            } => match field {
                ValueTypeSetting { owner, setting } if owner == kind.unconfigured() => {
                    *kind = kind.with_setting(setting, draft)?
                }
                PropertyTargetTag if kind.choice_kind() == ValueType::Reference => {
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
