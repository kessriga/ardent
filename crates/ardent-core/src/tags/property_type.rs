//! A configured property type, including the settings shared by all items in a list.

use super::{TypeSetting, ValueType};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceType {
    #[serde(
        default,
        rename = "target-tag",
        skip_serializing_if = "Option::is_none"
    )]
    target_tag: Option<String>,
}

impl ReferenceType {
    pub const TARGET_TAG: TypeSetting = TypeSetting {
        name: "target-tag",
        value_type: ValueType::Tag,
    };
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceItem {
    #[serde(deserialize_with = "super::composite::mapping")]
    pub reference: ReferenceType,
}

/// The type of a stored member, including constraints on a scalar or its list items.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum DeclaredType {
    Plain(ValueType),
    Reference {
        #[serde(deserialize_with = "super::composite::mapping")]
        reference: ReferenceType,
    },
    ReferenceList {
        #[serde(deserialize_with = "super::composite::mapping")]
        list: ReferenceItem,
    },
}

impl DeclaredType {
    pub fn kind(&self) -> ValueType {
        match self {
            Self::Plain(kind) => *kind,
            Self::Reference { .. } => ValueType::Reference,
            Self::ReferenceList { .. } => ValueType::ReferenceList,
        }
    }

    pub fn setting_fields(&self) -> &'static [TypeSetting] {
        match self.kind() {
            kind if kind.choice_kind() == ValueType::Reference => &[ReferenceType::TARGET_TAG],
            kind => kind.setting_fields(),
        }
    }

    pub fn setting_value(&self, setting: TypeSetting) -> Option<String> {
        if setting == ReferenceType::TARGET_TAG {
            self.target_tag().map(str::to_owned)
        } else {
            self.kind().setting_value(setting)
        }
    }

    pub fn with_setting(&self, setting: TypeSetting, draft: &str) -> Result<Self, String> {
        if setting == ReferenceType::TARGET_TAG {
            self.with_target_tag(draft)
        } else {
            self.kind().with_setting(setting, draft).map(Self::Plain)
        }
    }

    pub fn target_tag(&self) -> Option<&str> {
        match self {
            Self::Reference { reference }
            | Self::ReferenceList {
                list: ReferenceItem { reference },
            } => reference.target_tag.as_deref(),
            _ => None,
        }
    }

    pub fn with_target_tag(&self, tag: &str) -> Result<Self, String> {
        let kind = self.kind();
        if kind.choice_kind() != ValueType::Reference {
            return Err("target-tag requires a reference property".into());
        }
        if tag.is_empty() {
            return Ok(Self::Plain(kind));
        }
        let reference = ReferenceType {
            target_tag: Some(tag.into()),
        };
        Ok(if kind == ValueType::Reference {
            Self::Reference { reference }
        } else {
            Self::ReferenceList {
                list: ReferenceItem { reference },
            }
        })
    }
}

impl From<ValueType> for DeclaredType {
    fn from(kind: ValueType) -> Self {
        Self::Plain(kind)
    }
}

/// A property can also have a display-only type supplied by a read-only provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropertyType {
    Typed(DeclaredType),
    Named(String),
}

impl PropertyType {
    pub fn declared(&self) -> Option<&DeclaredType> {
        match self {
            Self::Typed(kind) => Some(kind),
            Self::Named(_) => None,
        }
    }

    pub fn target_tag(&self) -> Option<&str> {
        self.declared()?.target_tag()
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Typed(DeclaredType::Plain(kind)) => kind.type_name(),
            Self::Typed(DeclaredType::Reference { .. }) => ValueType::Reference.type_name(),
            Self::Typed(DeclaredType::ReferenceList { .. }) => ValueType::ReferenceList.type_name(),
            Self::Named(name) => name,
        }
    }
}

impl From<DeclaredType> for PropertyType {
    fn from(kind: DeclaredType) -> Self {
        Self::Typed(kind)
    }
}

impl From<ValueType> for PropertyType {
    fn from(kind: ValueType) -> Self {
        Self::Typed(kind.into())
    }
}
impl From<&str> for PropertyType {
    fn from(name: &str) -> Self {
        ValueType::from_member_type_name(name)
            .map(Self::from)
            .unwrap_or_else(|| Self::Named(name.into()))
    }
}

impl From<String> for PropertyType {
    fn from(name: String) -> Self {
        Self::from(name.as_str())
    }
}

impl From<&String> for PropertyType {
    fn from(name: &String) -> Self {
        Self::from(name.as_str())
    }
}

impl std::fmt::Display for PropertyType {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.as_str())
    }
}

impl PartialEq<&str> for PropertyType {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

// Read the earlier sibling spelling too. Always serialize the type-owned setting.
pub(super) mod member_fields {
    use super::*;
    #[derive(Serialize)]
    struct Written<'a> {
        #[serde(rename = "value-type")]
        kind: &'a DeclaredType,
    }
    #[derive(Deserialize)]
    struct Read {
        #[serde(rename = "value-type", alias = "type")]
        kind: DeclaredType,
        #[serde(default, rename = "target-tag")]
        legacy: Option<String>,
    }
    pub fn serialize<S: Serializer>(kind: &DeclaredType, out: S) -> Result<S::Ok, S::Error> {
        Written { kind }.serialize(out)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<DeclaredType, D::Error> {
        let Read { kind, legacy } = Read::deserialize(input)?;
        match legacy {
            None if kind.target_tag() == Some("") => {
                Err(serde::de::Error::custom("target-tag requires a tag ID"))
            }
            None if kind.target_tag().is_none() => Ok(kind.kind().into()),
            None => Ok(kind),
            Some(_) if kind.target_tag().is_some() => {
                Err(serde::de::Error::custom("target-tag declared twice"))
            }
            Some(tag) => kind.with_target_tag(&tag).map_err(serde::de::Error::custom),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tags::MemberDefinition;
    use serde_json::json;

    #[test]
    fn scalar_and_list_restrictions_round_trip_on_the_reference_type()
    -> Result<(), serde_json::Error> {
        let reference = json!({"reference": {"target-tag": "review"}});
        for (name, ty) in [
            ("reference", reference.clone()),
            ("list<reference>", json!({"list": reference})),
        ] {
            let nested = json!({"value-type": ty, "required": true});
            let current: MemberDefinition = serde_json::from_value(nested.clone())?;
            let legacy: MemberDefinition = serde_json::from_value(
                json!({"value-type": name, "target-tag": "review", "required": true}),
            )?;
            assert_eq!(current, legacy);
            assert_eq!(current.target_tag(), Some("review"));
            let encoded = serde_json::to_value(current)?;
            assert_eq!(encoded["value-type"], nested["value-type"]);
            assert!(encoded.get("target-tag").is_none());
        }
        Ok(())
    }

    #[test]
    fn restrictions_require_a_reference_type_and_one_source() {
        for invalid in [
            json!({"value-type": "string", "target-tag": "review"}),
            json!({"value-type": {"integer": {"target-tag": "review"}}}),
            json!({"value-type": {"reference": {"target-tag": "review"}}, "target-tag": "review"}),
            json!({"value-type": {"reference": {"target-tag": "review", "other": true}}}),
            json!({"value-type": "reference", "other": true}),
        ] {
            assert!(
                serde_json::from_value::<MemberDefinition>(invalid.clone()).is_err(),
                "{invalid}"
            );
        }
        for kind in [json!({"reference": {}}), json!({"list": {"reference": {}}})] {
            let parsed = serde_json::from_value::<MemberDefinition>(json!({"value-type": kind}))
                .expect("unrestricted type");
            assert!(parsed.target_tag().is_none());
        }
    }
}
