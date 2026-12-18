//! Preserve scalar wire names for plain types and store configured types as nested mappings.

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use serde::de::{MapAccess, Visitor, value::MapAccessDeserializer};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{Integer, IntegerBounds, ValueType};
use crate::config;
use arrayvec::ArrayString;

const PLAIN_TYPES: &[(&str, ValueType)] = &[
    ("command", ValueType::Command),
    ("list<property>", ValueType::PropertyList),
    ("list<command>", ValueType::CommandList),
    ("formula", ValueType::Formula),
    ("operation", ValueType::Operation),
    ("action", ValueType::Action),
    ("rule", ValueType::Rule),
    ("list<rule>", ValueType::RuleList),
    ("argument", ValueType::Argument),
    ("node", ValueType::Node),
    ("value", ValueType::Value),
    ("color", ValueType::Color),
    ("dyn", ValueType::Dyn),
    ("type", ValueType::TypeReference),
    ("nodepath", ValueType::NodePath),
    ("property", ValueType::Property),
    ("list<action>", ValueType::ActionList),
    ("list<argument>", ValueType::ArgumentList),
    ("list<node>", ValueType::NodeList),
    ("list<value>", ValueType::ValueList),
    ("string", ValueType::String),
    ("boolean", ValueType::Boolean),
    ("integer", ValueType::Integer),
    ("number", ValueType::Number),
    ("range", ValueType::Range),
    ("tag", ValueType::Tag),
    ("reference", ValueType::Reference),
    ("list<string>", ValueType::StringList),
    ("list<boolean>", ValueType::BooleanList),
    ("list<integer>", ValueType::IntegerList),
    ("list<number>", ValueType::NumberList),
    ("list<tag>", ValueType::TagList),
    ("list<reference>", ValueType::ReferenceList),
];

impl ValueType {
    fn plugin(name: &str) -> Option<Self> {
        let (package, local) = name.split_once('.')?;
        config::check_plugin_name(package).ok()?;
        if !local.starts_with(|c: char| c.is_ascii_alphabetic())
            || !local
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return None;
        }
        ArrayString::from(name).ok().map(Self::Plugin)
    }

    /// Resolve a type selector to a value type accepted by stored member declarations.
    pub fn from_member_type_name(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("TypeReference") {
            return Some(Self::TypeReference);
        }
        PLAIN_TYPES
            .iter()
            .map(|(_, kind)| *kind)
            .find(|kind| kind.type_name().eq_ignore_ascii_case(name))
            .or_else(|| Self::plugin(name))
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct IntegerType {
    integer: IntegerBounds,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ListType {
    #[serde(deserialize_with = "mapping")]
    list: IntegerType,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum TypeWire<'a> {
    Name(Cow<'a, str>),
    Integer(#[serde(deserialize_with = "mapping")] IntegerType),
    List(#[serde(deserialize_with = "mapping")] ListType),
}

// Serde structs also accept positional sequences. Property type descriptors require named keys.
pub(in crate::tags) fn mapping<'de, D, T>(input: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Mapping<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for Mapping<T> {
        type Value = T;

        fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
            out.write_str("a mapping with named fields")
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
            T::deserialize(MapAccessDeserializer::new(map))
        }
    }

    input.deserialize_map(Mapping(PhantomData))
}

impl<'de> Deserialize<'de> for IntegerBounds {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Endpoints {
            min: Option<Integer>,
            max: Option<Integer>,
        }
        let Endpoints { min, max } = mapping(input)?;
        Self { min, max }
            .validate()
            .map_err(serde::de::Error::custom)
    }
}

impl Serialize for ValueType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let wire = match *self {
            Self::Plugin(ref name) => return serializer.serialize_str(name),
            Self::BoundedInteger(integer) if integer != IntegerBounds::default() => {
                TypeWire::Integer(IntegerType { integer })
            }
            Self::BoundedIntegerList(integer) if integer != IntegerBounds::default() => {
                TypeWire::List(ListType {
                    list: IntegerType { integer },
                })
            }
            _ => {
                let plain = self.unconfigured();
                let (name, _) = PLAIN_TYPES
                    .iter()
                    .find(|(_, kind)| *kind == plain)
                    .ok_or_else(|| {
                        serde::ser::Error::custom(format!(
                            "{} cannot be stored as a property type",
                            self.type_name()
                        ))
                    })?;
                TypeWire::Name(Cow::Borrowed(name))
            }
        };
        wire.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ValueType {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;

        let (kind, bounds) = match TypeWire::deserialize(input)? {
            TypeWire::Name(name) => {
                return PLAIN_TYPES
                    .iter()
                    .find(|(spelling, _)| *spelling == name)
                    .map(|&(_, kind)| kind)
                    .or_else(|| Self::plugin(&name))
                    .ok_or_else(|| D::Error::custom(format!("unknown property type {name:?}")));
            }
            TypeWire::Integer(ty) => (Self::BoundedInteger(ty.integer), ty.integer),
            TypeWire::List(ListType { list }) => {
                (Self::BoundedIntegerList(list.integer), list.integer)
            }
        };
        Ok(if bounds == IntegerBounds::default() {
            kind.unconfigured()
        } else {
            kind
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn qualified_types_preserve_case_and_identity() -> Result<(), serde_json::Error> {
        for name in ["string", "boolean", "datetime.DateTime"] {
            let kind: super::ValueType = serde_json::from_value(json!(name))?;
            assert_eq!(serde_json::to_value(kind)?, name);
            assert_eq!(
                super::ValueType::from_member_type_name(kind.type_name()),
                Some(kind)
            );
        }
        for name in ["datetime.", ".DateTime", "datetime.a.b"] {
            assert!(serde_json::from_value::<super::ValueType>(json!(name)).is_err());
        }
        Ok(())
    }

    use super::*;
    use crate::tags::CompositeTypeSettings;
    use crate::yaml;

    #[test]
    fn yaml_and_json_round_trip_plain_and_configured_types()
    -> Result<(), Box<dyn std::error::Error>> {
        for &(name, kind) in PLAIN_TYPES {
            assert_eq!(serde_json::to_value(kind)?, json!(name));
            assert_eq!(serde_json::from_value::<ValueType>(json!(name))?, kind);
            assert_eq!(
                serde_saphyr::from_str::<ValueType>(&yaml::to_string(&kind)?)?,
                kind
            );
        }
        for name in ValueType::TYPE_NAMES {
            let kind = ValueType::from_member_type_name(name).ok_or("missing picker type")?;
            assert_eq!(kind.type_name(), *name);
            assert_eq!(
                serde_json::from_value::<ValueType>(serde_json::to_value(kind)?)?,
                kind
            );
        }
        let settings = IntegerBounds::setting_fields();
        for (kind, encoded) in [
            (
                ValueType::Integer,
                json!({"integer": {"min": i64::MIN, "max": u64::MAX}}),
            ),
            (
                ValueType::IntegerList,
                json!({"list": {"integer": {"min": i64::MIN, "max": u64::MAX}}}),
            ),
        ] {
            let configured = kind
                .with_setting(settings[0], &i64::MIN.to_string())?
                .with_setting(settings[1], &u64::MAX.to_string())?;
            assert_eq!(serde_json::to_value(configured)?, encoded);
            assert_eq!(
                serde_json::from_value::<ValueType>(encoded.clone())?,
                configured
            );
            let yaml = yaml::to_string(&configured)?;
            assert_eq!(serde_saphyr::from_str::<serde_json::Value>(&yaml)?, encoded);
            assert_eq!(serde_saphyr::from_str::<ValueType>(&yaml)?, configured);
        }
        Ok(())
    }

    #[test]
    fn omitted_and_null_endpoints_normalize_to_the_plain_type()
    -> Result<(), Box<dyn std::error::Error>> {
        for (source, canonical) in [
            ("{integer: {min: null}}", json!("integer")),
            ("{list: {integer: {}}}", json!("list<integer>")),
            (
                "{list: {integer: {min: null, max: 0}}}",
                json!({"list":{"integer":{"max":0}}}),
            ),
        ] {
            let kind: ValueType = serde_saphyr::from_str(source)?;
            assert_eq!(serde_json::to_value(kind)?, canonical);
        }
        Ok(())
    }

    #[test]
    fn rejects_nested_lists_unknown_settings_and_invalid_bounds() {
        for source in [
            r#"{"list":{"list":{"integer":{}}}}"#,
            r#"{"list":"integer"}"#,
            r#"[{"min":1}]"#,
            r#"{"integer":[1,3]}"#,
            r#"{"list":[{"min":1}]}"#,
            r#"{"list":{"integer":[1,3]}}"#,
            r#"{"integer":null}"#,
            r#"{"integer":{"step":2}}"#,
            r#"{"integer":{"min":"2"}}"#,
            r#"{"integer":{"min":true}}"#,
            r#"{"integer":{"min":1.5}}"#,
            r#"{"integer":{"min":18446744073709551616}}"#,
            r#"{"integer":{"max":-9223372036854775809}}"#,
            r#"{"list":{"integer":{"min":1,"max":0}}}"#,
            r#"{"integer":{},"list":{"integer":{}}}"#,
            r#"{"list":{"integer":{},"extra":2}}"#,
        ] {
            assert!(
                serde_json::from_str::<ValueType>(source).is_err(),
                "{source}"
            );
            assert!(
                serde_saphyr::from_str::<ValueType>(source).is_err(),
                "{source}"
            );
        }
    }
}
