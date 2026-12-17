use super::{DeclarationValue, FormatTag, PropertyDefinition, TagDefinitions, ValueType};
use crate::view::FieldValue;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DeclarationError {
    #[error(transparent)]
    Default(#[from] DefaultError),
    #[error("{0}")]
    Invalid(String),
}

impl From<String> for DeclarationError {
    fn from(reason: String) -> Self {
        Self::Invalid(reason)
    }
}

impl From<&str> for DeclarationError {
    fn from(reason: &str) -> Self {
        Self::Invalid(reason.into())
    }
}

impl From<DeclarationError> for String {
    fn from(error: DeclarationError) -> Self {
        error.to_string()
    }
}

#[derive(Debug, Error)]
pub enum DefaultError {
    #[error("{key}: expected a {kind} default, got {draft:?}")]
    Draft {
        key: String,
        kind: String,
        draft: String,
    },
    #[error("{key}: default {value:?} is outside the allowed values")]
    Excluded { key: String, value: FieldValue },
    #[error("Unknown value type {0}")]
    UnknownType(String),
    #[error("{key}: unknown value type {kind}")]
    UnknownPropertyType { key: String, kind: String },
    #[error("{key}: unknown value type {provider}")]
    MissingProvider { key: String, provider: String },
    #[error("Unknown property {0}")]
    UnknownProperty(String),
    #[error("{0} requires a value")]
    Required(String),
    #[error("{key}: default {value:?} is outside the permitted {kind} values")]
    Invalid {
        key: String,
        kind: String,
        value: FieldValue,
    },
    #[error("{key}: {reason}")]
    Validation { key: String, reason: String },
    #[error("{0}")]
    Child(String),
}

impl TagDefinitions {
    fn default_provider(&self, id: &str) -> Result<&FormatTag, DefaultError> {
        self.formats
            .get(id)
            .filter(|tag| tag.is_provider_type())
            .ok_or_else(|| DefaultError::UnknownType(id.into()))
    }

    /// A type's starting value, before checking the property's constraints.
    pub fn intrinsic_default(&self, kind: ValueType) -> Result<Option<FieldValue>, DefaultError> {
        Ok(match kind.unconfigured() {
            ValueType::String => Some(FieldValue::Text(String::new())),
            ValueType::Boolean => Some(FieldValue::Flag(false)),
            ValueType::Integer | ValueType::Number => Some(FieldValue::Integer(0)),
            ValueType::Range => Some(FieldValue::Text("0..0".into())),
            ValueType::Plugin(id) => self
                .default_provider(id.as_str())?
                .intrinsic_default
                .clone()
                .map(FieldValue::Text),
            list if list.item_type().is_some() => Some(FieldValue::Texts(Vec::new())),
            _ => None,
        })
    }

    pub fn suggestion(&self, key: &str, definition: &PropertyDefinition) -> Option<String> {
        let value = self.property_default(key, definition, |_| Ok(())).ok()??;
        let text = definition.kind()?.display(&value)?;
        definition.parse(&text)?;
        Some(text)
    }

    /// Request a starting value after ordinary lookup has found no value. The caller
    /// checks plugin text and node references against the current project.
    pub fn property_default(
        &self,
        key: &str,
        definition: &PropertyDefinition,
        validate: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<Option<FieldValue>, DefaultError> {
        let kind = definition.default_kind(key)?;
        let candidate = match (&definition.default, kind) {
            (explicit, ValueType::Plugin(id)) => {
                let provider = self.default_provider(id.as_str()).map_err(|_| {
                    DefaultError::MissingProvider {
                        key: key.into(),
                        provider: id.to_string(),
                    }
                })?;
                explicit
                    .as_ref()
                    .map(DeclarationValue::value)
                    .or_else(|| provider.intrinsic_default.clone().map(FieldValue::Text))
            }
            (Some(value), _) => Some(value.value()),
            (None, _) => self.intrinsic_default(kind)?,
        };
        let Some(candidate) = candidate else {
            return if definition.required {
                Err(DefaultError::Required(key.into()))
            } else {
                Ok(None)
            };
        };
        let (text, value) = definition.checked_default(key, candidate)?;
        if matches!(
            kind.choice_kind(),
            ValueType::Reference | ValueType::Plugin(_)
        ) {
            validate(&text).map_err(|reason| DefaultError::Validation {
                key: key.into(),
                reason,
            })?;
        }
        Ok(Some(value))
    }
}

impl PropertyDefinition {
    fn default_kind(&self, key: &str) -> Result<ValueType, DefaultError> {
        self.kind()
            .ok_or_else(|| DefaultError::UnknownPropertyType {
                key: key.into(),
                kind: self.value_type.as_str().into(),
            })
    }

    /// Check declaration constraints before plugins and project targets are available.
    pub(super) fn validate_declared_default(&self, key: &str) -> Result<(), DefaultError> {
        if let Some(value) = &self.default {
            self.checked_default(key, value.value())?;
        }
        Ok(())
    }

    fn checked_default(
        &self,
        key: &str,
        value: FieldValue,
    ) -> Result<(String, FieldValue), DefaultError> {
        let kind = self.default_kind(key)?;
        let invalid = || DefaultError::Invalid {
            key: key.into(),
            kind: kind.to_string(),
            value: value.clone(),
        };
        let text = kind.display(&value).ok_or_else(invalid)?;
        if let Some(parsed) = self.parse(&text) {
            return Ok((text, parsed));
        }
        if self.choices.allowed().is_some()
            && kind.parse_allowed(&text, self.choices.allowed()).is_none()
        {
            return Err(DefaultError::Excluded {
                key: key.into(),
                value,
            });
        }
        Err(invalid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, ConfigError};
    use std::error::Error;

    #[test]
    fn catalog_defaults_are_fixed_and_typed() -> Result<(), Box<dyn Error>> {
        let catalog = TagDefinitions::default();
        for &name in ValueType::TYPE_NAMES {
            let kind = ValueType::from_member_type_name(name).ok_or("missing type")?;
            let expected = match name {
                "String" => Some(""),
                "Boolean" => Some("false"),
                "Integer" | "Number" => Some("0"),
                "Range" => Some("0..0"),
                list if list.starts_with("List<") => Some("[]"),
                _ => None,
            };
            let value = catalog.intrinsic_default(kind)?;
            assert_eq!(value, expected.and_then(|s| kind.parse(s)), "{name}");
        }
        assert_eq!(
            ValueType::Range.field_values("0..0"),
            Some(vec!["0".into(), "0".into()])
        );
        Ok(())
    }

    #[test]
    fn typed_declarations_round_trip_and_reject_invalid_defaults() -> Result<(), Box<dyn Error>> {
        use crate::tags::MemberDefinition;
        use serde_json::json;
        for (kind, value) in [
            ("integer", json!(0)),
            ("boolean", json!(false)),
            ("string", json!("")),
            ("list<string>", json!([])),
        ] {
            let member: MemberDefinition =
                serde_json::from_value(json!({"type":kind,"default":value}))?;
            assert_eq!(serde_json::to_value(&member)?["default"], value);
            let def = member.property_definition();
            assert!(
                TagDefinitions::default()
                    .property_default("test", &def, |_| Err("unexpected context".into()))?
                    .is_some()
            );
        }
        for decl in [
            "{type: integer, default: null}",
            "{type: integer, default: false}",
            "{type: {integer: {min: 1}}, default: 0}",
            "{type: integer, allowed-values: [1, 2], default: 3}",
        ] {
            let yaml = format!(
                "schema: 1\ntag-definitions:\n  review:\n    properties:\n      priority: {decl}\n"
            );
            assert!(Config::from_yaml(&yaml).is_err(), "{decl}");
        }
        Ok(())
    }

    #[test]
    fn unknown_property_types_keep_both_names() {
        let property = PropertyDefinition::new("Unregistered", false);
        assert!(matches!(
            TagDefinitions::default().property_default("review.score", &property, |_| Ok(())),
            Err(DefaultError::UnknownPropertyType { key, kind }) if key == "review.score" && kind == "Unregistered"
        ));
    }

    #[test]
    fn invalid_defaults_identify_the_property_and_constraint() {
        let config = |declaration: &str| {
            Config::from_yaml(&format!(
                "schema: 1\ntag-definitions:\n  review:\n    properties:\n      item: {declaration}\n"
            ))
        };
        assert!(matches!(
            config("{type: integer, allowed-values: [1, 2], default: 3}"),
            Err(ConfigError::InvalidTags(DeclarationError::Default(DefaultError::Excluded {key, ..}))) if key == "review.item"
        ));
        assert!(matches!(
            config("{type: tag, default: missing}"),
            Err(ConfigError::InvalidTags(DeclarationError::Default(DefaultError::Validation {key, ..}))) if key == "review.item.default"
        ));
    }

    #[test]
    fn plugin_absence_is_distinct_from_an_unavailable_type_and_a_fixed_value()
    -> Result<(), Box<dyn Error>> {
        let mut catalog = TagDefinitions::default();
        for (name, default) in [
            ("datetime.DateTime", None),
            ("example.Day", Some("2028-02-29")),
            ("example.Code", Some("")),
        ] {
            let kind = ValueType::from_member_type_name(name).ok_or("missing plugin type")?;
            assert!(catalog.intrinsic_default(kind).is_err());
            let mut explicit = PropertyDefinition::new(name, false);
            assert!(matches!(
                catalog.property_default("review.due", &explicit, |_| Ok(())),
                Err(DefaultError::MissingProvider { key, provider }) if key == "review.due" && provider == name
            ));
            explicit.default = Some(DeclarationValue::Text("bad".into()));
            assert!(matches!(
                catalog.property_default("review.due", &explicit, |_| Ok(())),
                Err(DefaultError::MissingProvider { .. })
            ));
            let mut ty = FormatTag::value_type(None, vec![], &[]);
            ty.value_plugin = Some(name.split('.').next().ok_or("missing package")?.into());
            ty.intrinsic_default = default.map(str::to_owned);
            catalog.extend_format_metadata([(name.to_owned(), ty)].into());
            assert!(matches!(
                catalog.property_default("review.due", &explicit, |_| Err("invalid date".into())),
                Err(DefaultError::Validation { .. })
            ));
            let mut property = PropertyDefinition::new(name, false);
            assert_eq!(
                catalog.property_default("review.due", &property, |text| {
                    assert_eq!(Some(text), default);
                    Ok(())
                })?,
                default.map(|v| FieldValue::Text(v.into()))
            );
            property.required = true;
            assert_eq!(
                catalog
                    .property_default("review.due", &property, |text| {
                        assert_eq!(Some(text), default);
                        Ok(())
                    })
                    .is_ok(),
                default.is_some()
            );
        }
        Ok(())
    }

    #[test]
    fn changing_choices_cannot_exclude_an_authored_default() -> Result<(), Box<dyn Error>> {
        use crate::tags::{ChoiceEdit, MemberDefinition};
        let member: MemberDefinition = serde_json::from_str(r#"{"type":"integer","default":5}"#)?;
        assert!(
            ChoiceEdit::new(
                "review.priority",
                &member,
                &[],
                &[(None, FieldValue::Integer(3))],
                &Default::default()
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn a_default_is_not_an_inherited_value() -> Result<(), Box<dyn Error>> {
        let defs = Config::from_yaml(
            "schema: 1
tag-definitions:
  review:
    properties:
      score: integer
      priority: {type: integer, default: 5}
      count: {type: {integer: {min: 1}}}
      vote: {type: integer, allowed-values: [1, 2]}
      target: {type: reference, required: true}
",
        )?
        .tag_definitions;
        let get = |key| {
            let property = defs.property_definition(key).expect("missing property");
            defs.property_default(key, &property, |_| Err("unexpected context".into()))
        };
        assert_eq!(get("review.priority")?, Some(FieldValue::Integer(5)));
        assert_eq!(get("review.score")?, Some(FieldValue::Integer(0)));
        assert_eq!(
            get("system.root.show-when-empty")?,
            Some(FieldValue::Flag(true))
        );
        assert_eq!(defs.prototype_value("review", &[], "review.priority"), None);
        for key in ["review.count", "review.vote", "review.target"] {
            assert!(get(key).is_err(), "{key}");
        }
        Ok(())
    }
}
