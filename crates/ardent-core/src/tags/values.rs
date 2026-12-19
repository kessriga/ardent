//! Adapt Ardent's wire values while leaving project and provider checks in the host.
use ardent_model::{self as model, Entity, Error, Field, Fields, List, MemberId, Model, Value};

use super::{DefaultError, RangeValue, TYPE, TagDefinitions, ValueType};
use crate::view::FieldValue;

pub(super) struct Adapter {
    kind: ValueType,
    provider_default: Option<String>,
}

impl TagDefinitions {
    pub(super) fn value_adapter(&self, kind: ValueType) -> Result<Adapter, DefaultError> {
        let provider_default = if let ValueType::Plugin(id) = kind {
            self.formats
                .get(id.as_str())
                .filter(|tag| tag.is_provider_type())
                .ok_or_else(|| DefaultError::UnknownType(id.to_string()))?
                .intrinsic_default
                .clone()
        } else {
            None
        };
        Ok(Adapter {
            kind: kind.unconfigured(),
            provider_default,
        })
    }

    /// Register the type used by a project declaration. Providers supply validated canonical text.
    /// Use `Model::parse` to normalize input. Raw integers use `Integer` when they fit in i64,
    /// and raw ranges use the spelling produced by `RangeValue`.
    /// For bounded integers and lists, register `kind.unconfigured()` and keep the configured
    /// type on the property to validate its bounds.
    /// Declare the system type root, property prototype, contributing tags, list item and field
    /// types before resolving. Optional tag applications do not contribute to type inheritance.
    pub fn register_value_type(&self, model: &mut Model, kind: ValueType) -> Result<(), Error> {
        if kind != kind.unconfigured() {
            return Err(Error::Invalid(format!(
                "Register unconfigured {} and check bounds on the property",
                kind.type_name()
            )));
        }
        let type_id = |kind: ValueType| {
            self.type_entity(kind)
                .ok_or_else(|| Error::UnknownType(kind.to_string()))
        };
        let name = type_id(kind)?;
        let mut entity = Entity {
            base: Some(TYPE.into()),
            tags: self
                .declared_tag_refs(name)
                .filter(|reference| reference.contributes())
                .map(|reference| reference.id().to_owned())
                .collect(),
            property_base: Some(self.property_base(Some(kind)).into()),
            ..Entity::default()
        };
        if let Some(item) = kind.item_type() {
            let list = List {
                item: type_id(item)?.into(),
            };
            return model.register(name, entity, ListAdapter(list));
        }
        let adapter = self
            .value_adapter(kind)
            .map_err(|_| Error::UnknownType(name.into()))?;
        for field in kind.value_fields() {
            entity.fields.insert(
                field.name.into(),
                Field::required(type_id(field.value_type)?),
            );
        }
        model.register(name, entity, adapter)
    }
}

struct ListAdapter(List);

impl model::ValueType for ListAdapter {
    type Repr = Vec<Value>;

    fn item_type(&self) -> Option<&str> {
        self.0.item_type()
    }

    fn uses_ordered_item_equality(&self) -> bool {
        self.0.uses_ordered_item_equality()
    }

    fn parse(&self, _: &Model, text: &str) -> Result<Self::Repr, Error> {
        let items: Vec<FieldValue> = serde_json::from_str(text)?;
        Ok(items
            .into_iter()
            .map(|item| Value::new(&self.0.item, item))
            .collect())
    }

    fn format(&self, _: &Model, values: &Self::Repr) -> Result<String, Error> {
        let items = values
            .iter()
            .map(|value| {
                // Plain Ardent arrays have no place to store a concrete item type.
                if value.kind() != self.0.item {
                    return Err(Error::Representation(value.kind().into()));
                }
                value.native::<FieldValue>()
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(serde_json::to_string(&items)?)
    }

    fn equal(&self, model: &Model, a: &Self::Repr, b: &Self::Repr) -> Result<bool, Error> {
        self.0.equal(model, a, b)
    }

    fn intrinsic_default(&self) -> Option<Self::Repr> {
        self.0.intrinsic_default()
    }
}

impl model::ValueType for Adapter {
    type Repr = FieldValue;

    fn parse(&self, _: &Model, text: &str) -> Result<FieldValue, Error> {
        self.kind
            .parse(text)
            .ok_or_else(|| Error::Invalid(self.kind.to_string()))
    }

    fn format(&self, _: &Model, value: &FieldValue) -> Result<String, Error> {
        // Display drops the decimal point, so a whole float would parse as an integer.
        if let (ValueType::Number, FieldValue::Number(number)) = (self.kind, value)
            && number.is_finite()
        {
            return Ok(serde_json::to_string(number)?);
        }
        self.kind
            .display(value)
            .ok_or_else(|| Error::Invalid(self.kind.to_string()))
    }

    fn validate(&self, value: &FieldValue) -> Result<(), Error> {
        let text = self
            .kind
            .display(value)
            .ok_or_else(|| Error::Invalid(self.kind.to_string()))?;
        // Decoding must preserve the payload that property checks see.
        match (self.kind, value) {
            (_, FieldValue::Unsigned(n)) if i64::try_from(*n).is_ok() => {
                Err(Error::Representation(self.kind.to_string()))
            }
            (ValueType::Range, FieldValue::Text(raw)) if *raw != text => {
                Err(Error::Representation(self.kind.to_string()))
            }
            _ => Ok(()),
        }
    }

    fn equal(&self, _: &Model, a: &FieldValue, b: &FieldValue) -> Result<bool, Error> {
        let key = |value| {
            self.equality_key(value)
                .ok_or_else(|| Error::Invalid(self.kind.to_string()))
        };
        Ok(key(a)? == key(b)?)
    }

    fn equality_key(&self, value: &FieldValue) -> Option<String> {
        self.kind.choice_key(value)
    }

    fn intrinsic_default(&self) -> Option<FieldValue> {
        match self.kind {
            ValueType::String => Some(FieldValue::Text(String::new())),
            ValueType::Boolean => Some(FieldValue::Flag(false)),
            ValueType::Integer | ValueType::Number => Some(FieldValue::Integer(0)),
            ValueType::Range => Some(FieldValue::Text("0..0".into())),
            ValueType::Plugin(_) => self.provider_default.clone().map(FieldValue::Text),
            list if list.item_type().is_some() => Some(FieldValue::Texts(Vec::new())),
            _ => None,
        }
    }

    fn fields(&self, value: &FieldValue) -> Result<Fields, Error> {
        if self.kind != ValueType::Range {
            return Ok(Fields::new());
        }
        let FieldValue::Text(wire) = value else {
            return Err(Error::Representation(self.kind.to_string()));
        };
        let range = wire
            .parse::<RangeValue>()
            .map_err(|e| Error::Invalid(e.into()))?;
        Ok([("start", range.start), ("end", range.end)]
            .map(|(key, n)| {
                (
                    MemberId::new("system.Range", key),
                    Value::new("system.Integer", FieldValue::Integer(n)),
                )
            })
            .into())
    }

    fn replace_fields(&self, fields: Fields) -> Result<FieldValue, Error> {
        if self.kind != ValueType::Range {
            return Err(Error::Invalid(format!(
                "{} has no editable native fields",
                self.kind
            )));
        }
        let endpoint = |name| {
            let key = MemberId::new("system.Range", name);
            let field = fields
                .get(&key)
                .ok_or_else(|| Error::Required(key.clone()))?;
            if field.kind() != "system.Integer" {
                return Err(Error::Representation(field.kind().into()));
            }
            ValueType::Integer
                .display(field.native()?)
                .ok_or_else(|| Error::Invalid(key.to_string()))
        };
        let wire = self
            .kind
            .compose_fields(&[endpoint("start")?, endpoint("end")?])
            .map_err(Error::Invalid)?;
        Ok(FieldValue::Text(wire))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::tags::{FormatTag, PROPERTY};
    use ardent_model::{Inheritance, Property};
    use std::error::Error as StdError;

    fn model_with_system_roots() -> Result<Model, Error> {
        let mut model = Model::default();
        for id in [TYPE, PROPERTY] {
            model.declare(id, Entity::default())?;
        }
        Ok(model)
    }

    #[test]
    fn registered_types_keep_the_projects_contributing_tags() -> Result<(), Box<dyn StdError>> {
        let mut tags = Config::from_yaml(
            "schema: 1
tag-definitions:
  optional: {}
tag-extensions:
  system.Integer: {tags: [system.Number, {tag: optional, required: false}]}
  system.ListOfInteger: {tags: [system.ListOfNumber]}",
        )?
        .tag_definitions;
        tags.resolve_formats(Default::default(), Default::default())?;
        let mut model = model_with_system_roots()?;
        for kind in [
            ValueType::Integer,
            ValueType::Number,
            ValueType::IntegerList,
            ValueType::NumberList,
        ] {
            tags.register_value_type(&mut model, kind)?;
        }
        assert!(!tags.matches_tag("system.Integer", &[], "optional"));
        for (actual, expected, draft) in [
            ("system.Integer", "system.Number", "5"),
            ("system.ListOfInteger", "system.ListOfNumber", "[5]"),
        ] {
            assert!(tags.matches_tag(actual, &[], expected));
            assert!(model.is_assignable(expected, actual)?);
            assert!(!model.is_assignable(actual, expected)?);
            model.validate(expected, &model.parse(actual, draft)?)?;
        }
        Ok(())
    }

    #[test]
    fn integer_bounds_stay_on_the_property() -> Result<(), Error> {
        let tags = TagDefinitions::default();
        let mut model = Model::default();
        for kind in [ValueType::Integer, ValueType::IntegerList] {
            let fields = kind.setting_fields();
            let bounded = kind
                .with_setting(fields[0], "1")
                .expect("minimum")
                .with_setting(fields[1], "10")
                .expect("maximum");
            assert!(matches!(
                tags.register_value_type(&mut model, bounded),
                Err(Error::Invalid(_))
            ));
            tags.register_value_type(&mut model, bounded.unconfigured())?;
            for n in [0, 1, 10, 11] {
                let draft = if kind.item_type().is_some() {
                    format!("[{n}]")
                } else {
                    n.to_string()
                };
                assert_eq!(bounded.parse(&draft).is_some(), (1..=10).contains(&n));
            }
        }
        Ok(())
    }

    #[test]
    fn registered_lists_use_typed_items_and_keep_ardent_wire_text() -> Result<(), Error> {
        let tags = TagDefinitions::default();
        let mut model = model_with_system_roots()?;
        for kind in [
            ValueType::NumberList,
            ValueType::StringList,
            ValueType::Number,
            ValueType::String,
        ] {
            tags.register_value_type(&mut model, kind)?;
        }
        for (kind, base, local, expected) in [
            (
                "system.ListOfString",
                r#"["a"]"#,
                r#"["a","b"]"#,
                r#"["a","b"]"#,
            ),
            ("system.ListOfNumber", "[1,2]", "[1.0,3,3]", "[1,2,3]"),
        ] {
            let child = format!("{kind}-child");
            let owner = format!("{kind}-base");
            let key = MemberId::new(&owner, "items");
            model.declare(
                &owner,
                Entity {
                    properties: [(
                        "items".into(),
                        Property {
                            inheritance: Inheritance::Union,
                            ..Property::new(kind)
                        },
                    )]
                    .into(),
                    ..Entity::default()
                },
            )?;
            model.declare(
                &child,
                Entity {
                    base: Some(owner.clone()),
                    ..Entity::default()
                },
            )?;
            assert_eq!(
                model.format(&model.default_for(&key)?.expect("empty list"))?,
                "[]"
            );
            model.assign(&owner, &key, model.parse(kind, base)?)?;
            model.assign(&child, &key, model.parse(kind, local)?)?;
            let instance = model.resolve(&child)?;
            let value = instance.value(&key)?.expect("union");
            assert_eq!(model.format(value)?, expected);
            let (_, decoded) = model.decode(&model.encode(&key, value)?)?;
            assert!(model.equal(&decoded, value)?);
        }
        let numbers = "system.ListOfNumber";
        assert!(!model.equal(
            &model.parse(numbers, "[1,2]")?,
            &model.parse(numbers, "[2,1]")?
        )?);
        assert!(model.equal(
            &model.parse(numbers, "[1]")?,
            &model.parse(numbers, "[1.0]")?
        )?);
        assert!(model.parse(numbers, r#"["1"]"#).is_err());
        Ok(())
    }

    #[test]
    fn union_indexes_registered_ardent_lists_by_their_items() -> Result<(), Error> {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct CountedString(Arc<AtomicUsize>);

        impl model::ValueType for CountedString {
            type Repr = FieldValue;

            fn parse(&self, _: &Model, text: &str) -> Result<FieldValue, Error> {
                Ok(FieldValue::Text(text.into()))
            }

            fn format(&self, _: &Model, value: &FieldValue) -> Result<String, Error> {
                ValueType::String
                    .display(value)
                    .ok_or_else(|| Error::Invalid("expected text".into()))
            }

            fn equal(&self, _: &Model, a: &FieldValue, b: &FieldValue) -> Result<bool, Error> {
                self.0.fetch_add(1, Ordering::Relaxed);
                Ok(a == b)
            }

            fn equality_key(&self, value: &FieldValue) -> Option<String> {
                ValueType::String.choice_key(value)
            }
        }

        let mut model = model_with_system_roots()?;
        let comparisons = Arc::new(AtomicUsize::new(0));
        model.register(
            "system.String",
            Entity::default(),
            CountedString(comparisons.clone()),
        )?;
        TagDefinitions::default().register_value_type(&mut model, ValueType::StringList)?;
        let kind = "system.ListOfString";
        model.register("Groups", Entity::default(), List { item: kind.into() })?;
        let mut groups = Property::new("Groups");
        groups.inheritance = Inheritance::Union;
        model.declare(
            "board",
            Entity {
                properties: [("groups".into(), groups)].into(),
                ..Entity::default()
            },
        )?;
        let key = MemberId::new("board", "groups");
        let first = model.parse(kind, r#"["a","b"]"#)?;
        let second = model.parse(kind, r#"["b","a"]"#)?;
        let duplicate = model.parse(kind, r#"["a","b"]"#)?;
        let input = Value::new("Groups", vec![first.clone(), second.clone(), duplicate]);
        model.assign("board", &key, input)?;
        let board = model.resolve("board")?;
        let combined = board.value(&key)?.expect("combined groups");
        assert_eq!(comparisons.load(Ordering::Relaxed), 0);
        assert!(model.equal(combined, &Value::new("Groups", vec![first, second]))?);
        Ok(())
    }

    #[test]
    fn raw_integers_must_use_the_variant_that_decoding_restores() -> Result<(), Error> {
        let tags = TagDefinitions::default();
        let mut model = model_with_system_roots()?;
        for kind in [
            ValueType::Integer,
            ValueType::Number,
            ValueType::Value,
            ValueType::Dyn,
        ] {
            tags.register_value_type(&mut model, kind)?;
            let ty = tags.type_entity(kind).expect("registered type");
            let owner = format!("meter-{ty}");
            let key = MemberId::new(&owner, "reading");
            model.declare(
                &owner,
                Entity {
                    properties: [("reading".into(), Property::new(ty))].into(),
                    ..Entity::default()
                },
            )?;
            let max = i64::MAX as u64;
            for n in [0, 1, max - 1, max, max + 1, u64::MAX] {
                let parsed = model.parse(ty, &n.to_string())?;
                model.assign(&owner, &key, parsed.clone())?;
                let raw = Value::new(ty, FieldValue::Unsigned(n));
                assert_eq!(model.assign(&owner, &key, raw.clone()).is_ok(), n > max);
                assert_eq!(model.encode(&key, &raw).is_ok(), n > max);
                let meter = model.resolve(&owner)?;
                let reading = meter.value(&key)?.expect("reading");
                let (_, decoded) = model.decode(&model.encode(&key, reading)?)?;
                assert_eq!(
                    reading.native::<FieldValue>()?,
                    parsed.native::<FieldValue>()?
                );
                assert_eq!(
                    decoded.native::<FieldValue>()?,
                    reading.native::<FieldValue>()?
                );
            }
        }
        tags.register_value_type(&mut model, ValueType::IntegerList)?;
        let item = Value::new("system.Integer", FieldValue::Unsigned(1));
        let list = Value::new("system.ListOfInteger", vec![item]);
        assert!(model.validate(list.kind(), &list).is_err());
        Ok(())
    }

    #[test]
    fn number_lists_round_trip_float_samples_without_changing_their_representation()
    -> Result<(), Error> {
        let tags = TagDefinitions::default();
        let mut model = model_with_system_roots()?;
        for kind in [ValueType::Number, ValueType::NumberList] {
            tags.register_value_type(&mut model, kind)?;
        }
        let kind = "system.ListOfNumber";
        let mut readings = Property::new(kind);
        readings.check = Some(|list| {
            for item in list.native::<Vec<Value>>()? {
                if !matches!(item.native::<FieldValue>()?, FieldValue::Number(_)) {
                    return Err(Error::Invalid("expected a floating-point reading".into()));
                }
            }
            Ok(())
        });
        model.declare(
            "meter",
            Entity {
                properties: [("readings".into(), readings)].into(),
                ..Entity::default()
            },
        )?;
        let key = MemberId::new("meter", "readings");
        let text = "[1.0,-0.0,1.5]";
        let value = model.parse(kind, text)?;
        model.assign("meter", &key, value.clone())?;
        let (_, decoded) = model.decode(&model.encode(&key, &value)?)?;
        assert_eq!(model.format(&decoded)?, text);
        assert!(
            model
                .assign("meter", &key, model.parse(kind, "[1]")?)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn a_plain_array_cannot_preserve_a_subtype_but_model_encoding_can() -> Result<(), Error> {
        let tags = TagDefinitions::default();
        let mut model = model_with_system_roots()?;
        for kind in [ValueType::String, ValueType::StringList] {
            tags.register_value_type(&mut model, kind)?;
        }
        model.register(
            "Name",
            Entity {
                base: Some("system.String".into()),
                ..Entity::default()
            },
            tags.value_adapter(ValueType::String).expect("built-in"),
        )?;
        let kind = "system.ListOfString";
        model.declare(
            "issue",
            Entity {
                properties: [("labels".into(), Property::new(kind))].into(),
                ..Entity::default()
            },
        )?;
        let key = MemberId::new("issue", "labels");
        let value = Value::new(kind, vec![model.parse("Name", "Ada")?]);
        assert!(matches!(model.format(&value), Err(Error::Representation(id)) if id == "Name"));
        let (_, decoded) = model.decode(&model.encode(&key, &value)?)?;
        assert!(model.equal(&decoded, &value)?);
        Ok(())
    }

    #[test]
    fn project_and_provider_values_keep_their_types_and_wire_spellings() -> Result<(), Error> {
        let mut tags = TagDefinitions::default();
        let mut date = FormatTag::value_type(
            Some("datetime.date-property".into()),
            vec!["date".into()],
            &[],
        );
        date.value_plugin = Some("datetime".into());
        let kind = ValueType::from_member_type_name("datetime.DateTime").expect("plugin type");
        let mut model = Model::default();
        assert!(tags.register_value_type(&mut model, kind).is_err());
        tags.extend_format_metadata([("datetime.DateTime".into(), date)].into());
        for ty in [ValueType::Integer, ValueType::Range, kind] {
            tags.register_value_type(&mut model, ty)?;
        }
        for base in [TYPE, PROPERTY, "datetime.date-property"] {
            model.declare(base, Entity::default())?;
        }
        for (owner, ty, text, base) in [
            ("span", "system.Range", "2..5", PROPERTY),
            (
                "due",
                "datetime.DateTime",
                "2028-02-29",
                "datetime.date-property",
            ),
        ] {
            model.declare(
                owner,
                Entity {
                    properties: [("value".into(), Property::new(ty))].into(),
                    ..Entity::default()
                },
            )?;
            let key = MemberId::new(owner, "value");
            let value = model.parse(ty, text)?;
            model.assign(owner, &key, value.clone())?;
            assert_eq!(model.resolve(owner)?.property(&key)?.prototype, Some(base));
            let (decoded_key, decoded) = model.decode(&model.encode(&key, &value)?)?;
            assert_eq!(decoded_key, key);
            assert_eq!(model.format(&decoded)?, text);
            if ty == "system.Range" {
                let raw = Value::new(ty, FieldValue::Text("02..05".into()));
                assert!(model.assign(owner, &key, raw.clone()).is_err());
                assert!(model.encode(&key, &raw).is_err());
                assert_eq!(
                    model.parse(ty, "02..05")?.native::<FieldValue>()?,
                    decoded.native::<FieldValue>()?
                );
                assert_eq!(model.fields(&decoded)?.len(), 2);
                let end = MemberId::new(ty, "end");
                let endpoint = |n| Value::new("system.Integer", FieldValue::Integer(n));
                assert!(
                    model
                        .edit_field(owner, &key, &end, Some(endpoint(1)))
                        .is_err()
                );
                model.edit_field(owner, &key, &end, Some(endpoint(8)))?;
                let span = model.resolve(owner)?;
                assert_eq!(
                    model.format(span.value(&key)?.expect("updated range"))?,
                    "2..8"
                );
            }
        }
        Ok(())
    }
}
