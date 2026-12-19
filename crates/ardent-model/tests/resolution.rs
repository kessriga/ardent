use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ardent_model::{
    Action, Calculation, Contribution, Entity, Error, Field, Fields, Inheritance, List, MemberId,
    Model, Property, Record, Rule, Source, Value, ValueType,
};

fn integer(i: i64) -> Value {
    Value::new("Integer", i)
}

fn list(model: &Model, numbers: &[&str]) -> Result<Value, Error> {
    let values = numbers
        .iter()
        .map(|n| model.parse("Number", n))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::new("Numbers", values))
}

fn lists() -> Result<Model, Error> {
    list_model("Numbers", "Number")
}

fn list_model(kind: &str, item: &str) -> Result<Model, Error> {
    let mut model = Model::new();
    model.register(kind, Entity::default(), List { item: item.into() })?;
    model.declare(
        "base",
        Entity {
            properties: [
                ("replace".into(), Property::new(kind)),
                (
                    "union".into(),
                    Property {
                        inheritance: Inheritance::Union,
                        ..Property::new(kind)
                    },
                ),
            ]
            .into(),
            ..Entity::default()
        },
    )?;
    model.declare(
        "ticket",
        Entity {
            base: Some("base".into()),
            ..Entity::default()
        },
    )?;
    Ok(model)
}

#[test]
fn prototype_errors_are_structural() -> Result<(), Error> {
    let mut model = Model::new();
    model.declare(
        "a",
        Entity {
            base: Some("b".into()),
            ..Entity::default()
        },
    )?;
    assert!(matches!(model.resolve("a"),Err(Error::Unknown(name)) if name=="b"));
    model.declare(
        "b",
        Entity {
            tags: vec!["a".into()],
            ..Entity::default()
        },
    )?;
    assert!(matches!(model.resolve("a"), Err(Error::Cycle(_))));
    Ok(())
}

#[test]
fn property_operations_share_declaration_checks() -> Result<(), Error> {
    let key = MemberId::new("root", "x");
    let owner = |property| Entity {
        properties: [("x".into(), property)].into(),
        ..Entity::default()
    };
    let mut sender = Model::new();
    sender.declare("root", owner(Property::new("Integer")))?;
    let bytes = sender.encode(&key, &integer(5))?;
    for invalid_owner in [
        Entity {
            base: Some("missing".into()),
            ..owner(Property::new("Integer"))
        },
        Entity {
            tags: vec!["root".into()],
            ..owner(Property::new("Integer"))
        },
        owner(Property {
            inheritance: Inheritance::Union,
            ..Property::new("Integer")
        }),
        owner(Property {
            default: Some(Value::new("Boolean", false)),
            ..Property::new("Integer")
        }),
    ] {
        let mut model = Model::new();
        model.declare("root", invalid_owner)?;
        assert!(model.resolve("root").is_err());
        assert!(model.assign("root", &key, integer(5)).is_err());
        assert!(model.default_for(&key).is_err());
        assert!(model.encode(&key, &integer(5)).is_err());
        assert!(model.decode(&bytes).is_err());
    }

    let mut model = Model::new();
    model.register(
        "Data",
        Entity {
            property_base: Some("prototype".into()),
            ..Entity::default()
        },
        Record,
    )?;
    model.register(
        "Wrapper",
        Entity {
            fields: [("data".into(), Field::optional("Data"))].into(),
            ..Entity::default()
        },
        Record,
    )?;
    let mut root = owner(Property::new("Data"));
    // Encounter Data through a field before checking its property prototype on root.x.
    root.properties
        .insert("first".into(), Property::new("Wrapper"));
    model.declare("root", root)?;
    let value = Value::new("Data", Fields::new());
    assert!(matches!(model.resolve("root"), Err(Error::Unknown(id)) if id == "prototype"));
    assert!(matches!(
        model.assign("root", &key, value.clone()),
        Err(Error::Unknown(_))
    ));
    assert!(model.default_for(&key).is_err());
    assert!(model.encode(&key, &value).is_err());
    model.declare(
        "prototype",
        Entity {
            base: Some("ancestor".into()),
            ..Entity::default()
        },
    )?;
    assert!(model.assign("root", &key, value).is_err());
    assert!(matches!(model.resolve("root"), Err(Error::Unknown(id)) if id == "ancestor"));
    model.declare("ancestor", Entity::default())?;
    let root = model.resolve("root")?;
    assert_eq!(root.property(&key)?.prototype, Some("prototype"));
    assert!(root.value(&key)?.is_none());
    Ok(())
}

#[test]
fn repeated_overrides_and_requirements_share_the_same_owner_scope() -> Result<(), Error> {
    let mut model = Model::new();
    let key = MemberId::new("root", "x");
    model.declare(
        "root",
        Entity {
            properties: [("x".into(), Property::new("Integer"))].into(),
            ..Entity::default()
        },
    )?;
    let mut previous = "root".to_owned();
    for i in 1..=1024 {
        let name = format!("node-{i}");
        model.declare(
            &name,
            Entity {
                base: Some(previous),
                values: [(key.clone(), Contribution::Set(integer(i)))].into(),
                requirements: [key.clone()].into(),
                ..Entity::default()
            },
        )?;
        previous = name;
    }
    let instance = model.resolve(&previous)?;
    assert_eq!(*instance.value(&key)?.expect("x").native::<i64>()?, 1024);
    assert_eq!(instance.requirements[&key].len(), 1024);
    Ok(())
}

#[test]
fn a_wide_override_can_only_use_its_own_ancestors() -> Result<(), Error> {
    let mut model = Model::new();
    let mut bridge = Entity::default();
    let mut siblings = Entity::default();
    let mut ticket = Entity {
        base: Some("bridge".into()),
        ..Entity::default()
    };
    for i in 0..256 {
        let owner = format!("tag-{i}");
        let key = MemberId::new(&owner, "x");
        model.declare(
            &owner,
            Entity {
                properties: [("x".into(), Property::new("Integer"))].into(),
                ..Entity::default()
            },
        )?;
        bridge.tags.push(owner);
        let sibling = format!("override-{i}");
        model.declare(
            &sibling,
            Entity {
                base: Some("bridge".into()),
                values: [(key.clone(), Contribution::Set(integer(i)))].into(),
                requirements: [key.clone()].into(),
                ..Entity::default()
            },
        )?;
        siblings.tags.push(sibling);
        ticket
            .values
            .insert(key.clone(), Contribution::Set(integer(i)));
        ticket.requirements.insert(key);
    }
    model.declare("bridge", bridge)?;
    model.declare("siblings", siblings)?;
    model.declare("ticket", ticket.clone())?;
    let key = MemberId::new("tag-255", "x");
    model.declare(
        "review",
        Entity {
            base: Some("bridge".into()),
            requirements: [key.clone()].into(),
            ..Entity::default()
        },
    )?;
    model.declare(
        "child",
        Entity {
            base: Some("ticket".into()),
            tags: vec!["review".into()],
            ..Entity::default()
        },
    )?;
    for (id, contributors) in [("ticket", 1), ("siblings", 1), ("child", 2)] {
        let instance = model.resolve(id)?;
        assert_eq!(instance.requirements.len(), 256);
        assert_eq!(instance.requirements[&key].len(), contributors);
        assert_eq!(*instance.value(&key)?.expect("x").native::<i64>()?, 255);
    }

    ticket.base = Some("tag-0".into());
    model.declare("partial", ticket)?;
    model.declare(
        "combined",
        Entity {
            tags: vec!["bridge".into(), "partial".into()],
            ..Entity::default()
        },
    )?;
    assert!(
        matches!(model.resolve("combined"), Err(Error::Undeclared(member)) if member == MemberId::new("tag-1", "x"))
    );
    Ok(())
}

#[test]
fn each_requirement_must_be_available_on_its_own_contributor() -> Result<(), Error> {
    let mut model = Model::new();
    let key = MemberId::new("issue", "priority");
    model.declare(
        "issue",
        Entity {
            properties: [("priority".into(), Property::new("Integer"))].into(),
            ..Entity::default()
        },
    )?;
    model.declare(
        "other",
        Entity {
            requirements: [key.clone()].into(),
            ..Entity::default()
        },
    )?;
    for (name, tags) in [("first", ["issue", "other"]), ("last", ["other", "issue"])] {
        model.declare(
            name,
            Entity {
                tags: tags.map(String::from).into(),
                ..Entity::default()
            },
        )?;
        assert!(matches!(model.resolve(name), Err(Error::Undeclared(member)) if member == key));
    }
    Ok(())
}

#[test]
fn siblings_cannot_lend_each_other_write_access() -> Result<(), Error> {
    let key = MemberId::new("issue", "priority");
    for input in [Contribution::Set(integer(9)), Contribution::Clear] {
        let mut model = Model::new();
        model.declare(
            "other",
            Entity {
                values: [(key.clone(), input)].into(),
                ..Entity::default()
            },
        )?;
        model.declare(
            "issue",
            Entity {
                properties: [("priority".into(), Property::new("Integer"))].into(),
                ..Entity::default()
            },
        )?;
        model.assign("issue", &key, integer(5))?;
        assert!(matches!(
            model.assign("other", &key, integer(9)),
            Err(Error::Undeclared(_))
        ));
        for (id, tags) in [("a", ["issue", "other"]), ("b", ["other", "issue"])] {
            model.declare(
                id,
                Entity {
                    tags: tags.map(String::from).into(),
                    ..Entity::default()
                },
            )?;
            assert!(matches!(model.resolve(id), Err(Error::Undeclared(k)) if k == key));
        }
    }
    Ok(())
}

#[test]
fn replacement_clear_and_restore_are_distinct_from_an_empty_list() -> Result<(), Error> {
    let mut model = lists()?;
    let key = MemberId::new("base", "replace");
    model.assign("base", &key, list(&model, &["1", "2"])?)?;
    assert!(model.resolve("ticket")?.property(&key)?.local.is_none());
    let empty = list(&model, &[])?;
    model.assign("ticket", &key, empty.clone())?;
    assert!(model.equal(
        model.resolve("ticket")?.value(&key)?.expect("present"),
        &empty
    )?);
    model.clear("ticket", &key)?;
    let changed = list(&model, &["2", "2"])?;
    model.assign("base", &key, changed.clone())?;
    let cleared = model.resolve("ticket")?;
    assert!(cleared.value(&key)?.is_none());
    assert_eq!(cleared.property(&key)?.sources, [Source::Entity("ticket")]);
    assert!(matches!(
        cleared.property(&key)?.local,
        Some(Contribution::Clear)
    ));
    model.restore("ticket", &key)?;
    assert!(model.equal(
        model.resolve("ticket")?.value(&key)?.expect("restored"),
        &changed
    )?);
    Ok(())
}

#[test]
fn union_preserves_raw_lists_and_typed_first_occurrences() -> Result<(), Error> {
    let mut model = lists()?;
    let key = MemberId::new("base", "union");
    assert!(model.resolve("ticket")?.value(&key)?.is_none());
    model.assign("ticket", &key, list(&model, &[])?)?;
    assert!(model.resolve("ticket")?.value(&key)?.is_some());
    let base = list(&model, &["1", "2"])?;
    let local = list(&model, &["1.0", "3", "3"])?;
    model.assign("base", &key, base.clone())?;
    model.assign("ticket", &key, local.clone())?;
    let ticket = model.resolve("ticket")?;
    let property = ticket.property(&key)?;
    assert_eq!(
        property.sources,
        [Source::Entity("base"), Source::Entity("ticket")]
    );
    let combined = ticket.value(&key)?.expect("combined");
    assert!(model.equal(combined, &list(&model, &["1", "2", "3"])?)?);
    assert!(model.equal(property.replacement.expect("local"), &local)?);
    let (_, decoded) = model.decode(&model.encode(&key, combined)?)?;
    assert!(model.equal(&decoded, combined)?);
    model.clear("ticket", &key)?;
    assert!(model.equal(
        model.resolve("ticket")?.value(&key)?.expect("inherited"),
        &base
    )?);
    model.declare(
        "invalid",
        Entity {
            properties: [(
                "scalar".into(),
                Property {
                    inheritance: Inheritance::Union,
                    ..Property::new("Integer")
                },
            )]
            .into(),
            ..Entity::default()
        },
    )?;
    assert!(model.resolve("invalid").is_err());
    Ok(())
}

#[test]
fn union_keeps_the_first_sign_of_zero() -> Result<(), Error> {
    let mut model = lists()?;
    let key = MemberId::new("base", "union");
    model.assign("base", &key, list(&model, &["-0", "0", "1.0", "1"])?)?;
    let resolved = model.resolve("base")?;
    let numbers = resolved
        .value(&key)?
        .expect("present")
        .native::<Vec<Value>>()?;
    assert_eq!(numbers.len(), 2);
    assert!(numbers[0].native::<f64>()?.is_sign_negative());
    Ok(())
}

#[test]
fn union_keeps_the_first_order_of_an_unordered_pair() -> Result<(), Error> {
    struct Pair(List);

    impl ValueType for Pair {
        type Repr = Vec<Value>;

        fn item_type(&self) -> Option<&str> {
            self.0.item_type()
        }

        fn parse(&self, model: &Model, text: &str) -> Result<Vec<Value>, Error> {
            self.0.parse(model, text)
        }

        fn format(&self, model: &Model, items: &Vec<Value>) -> Result<String, Error> {
            self.0.format(model, items)
        }

        fn validate(&self, items: &Vec<Value>) -> Result<(), Error> {
            if items.len() != 2 {
                return Err(Error::Invalid("expected a pair".into()));
            }
            Ok(())
        }

        fn equal(&self, model: &Model, a: &Vec<Value>, b: &Vec<Value>) -> Result<bool, Error> {
            let reversed = b.iter().rev().cloned().collect();
            Ok(self.0.equal(model, a, b)? || self.0.equal(model, a, &reversed)?)
        }
    }

    let mut model = list_model("Pairs", "Pair")?;
    model.register(
        "Pair",
        Entity::default(),
        Pair(List {
            item: "Integer".into(),
        }),
    )?;
    let key = MemberId::new("base", "union");
    let pair = |a, b| Value::new("Pair", vec![integer(a), integer(b)]);
    model.assign("base", &key, Value::new("Pairs", vec![pair(1, 2)]))?;
    model.assign(
        "ticket",
        &key,
        Value::new("Pairs", vec![pair(2, 1), pair(1, 3)]),
    )?;
    let ticket = model.resolve("ticket")?;
    let actual = ticket.value(&key)?.expect("combined pairs");
    let expected = Value::new("Pairs", vec![pair(1, 2), pair(1, 3)]);
    assert_eq!(model.format(actual)?, model.format(&expected)?);
    Ok(())
}

enum Label {
    Indexed(Arc<AtomicUsize>),
    Unindexed,
}

impl ValueType for Label {
    type Repr = String;

    fn parse(&self, _: &Model, text: &str) -> Result<String, Error> {
        Ok(text.into())
    }

    fn format(&self, _: &Model, value: &String) -> Result<String, Error> {
        Ok(value.clone())
    }

    fn equal(&self, _: &Model, a: &String, b: &String) -> Result<bool, Error> {
        if let Self::Indexed(comparisons) = self {
            comparisons.fetch_add(1, Ordering::Relaxed);
        }
        Ok(a.eq_ignore_ascii_case(b))
    }

    fn equality_key(&self, value: &String) -> Option<String> {
        match self {
            Self::Indexed(_) => Some(value.to_ascii_lowercase()),
            Self::Unindexed => None,
        }
    }
}

#[test]
fn record_union_indexes_keyed_fields_and_compares_others() -> Result<(), Error> {
    let mut model = lists()?;
    let comparisons = Arc::new(AtomicUsize::new(0));
    model.register(
        "Label",
        Entity::default(),
        Label::Indexed(comparisons.clone()),
    )?;
    model.register(
        "Alias",
        Entity {
            base: Some("Label".into()),
            ..Entity::default()
        },
        Label::Unindexed,
    )?;
    model.register(
        "Labels",
        Entity::default(),
        List {
            item: "Label".into(),
        },
    )?;
    model.register(
        "A",
        Entity {
            fields: [
                ("x".into(), Field::optional("Number")),
                ("y".into(), Field::optional("Number")),
                ("series".into(), Field::optional("Numbers")),
                ("child".into(), Field::optional("A")),
                ("label".into(), Field::optional("Label")),
                ("labels".into(), Field::optional("Labels")),
            ]
            .into(),
            ..Entity::default()
        },
        Record,
    )?;
    model.register(
        "B",
        Entity {
            base: Some("A".into()),
            ..Entity::default()
        },
        Record,
    )?;
    model.register("Records", Entity::default(), List { item: "A".into() })?;
    model.declare(
        "test",
        Entity {
            properties: [(
                "items".into(),
                Property {
                    inheritance: Inheritance::Union,
                    ..Property::new("Records")
                },
            )]
            .into(),
            ..Entity::default()
        },
    )?;
    let key = MemberId::new("test", "items");
    let record = |name, value| Value::new("A", Fields::from([(MemberId::new("A", name), value)]));
    let labels = |kind: &str, names: &[&str]| {
        let items: Vec<_> = names
            .iter()
            .map(|name| Value::new(kind, (*name).to_owned()))
            .collect();
        record("labels", Value::new("Labels", items))
    };
    let expected = vec![
        record("x", model.parse("Number", "-0")?),
        record("y", model.parse("Number", "0")?),
        record("child", Value::new("A", Fields::new())),
        record("child", Value::new("B", Fields::new())),
        record("series", list(&model, &["-0"])?),
        record("series", list(&model, &["1"])?),
        record("label", model.parse("Label", "Urgent")?),
        record("label", model.parse("Label", "Later")?),
        labels("Label", &[]),
        labels("Label", &["One", "Two"]),
        labels("Label", &["Two", "One"]),
        labels("Alias", &["First"]),
        Value::new("A", Fields::new()),
        Value::new("B", Fields::new()),
    ];
    let mut items = expected.clone();
    items.extend([
        record("x", model.parse("Number", "0")?),
        record("series", list(&model, &["0"])?),
        record("label", model.parse("Label", "URGENT")?),
        labels("Label", &[]),
        labels("Label", &["ONE", "two"]),
        labels("Alias", &["FIRST"]),
        Value::new("A", Fields::new()),
    ]);
    model.assign("test", &key, Value::new("Records", items))?;
    let resolved = model.resolve("test")?;
    let combined = resolved.value(&key)?.expect("present");
    assert_eq!(comparisons.load(Ordering::Relaxed), 0);
    assert!(model.equal(combined, &Value::new("Records", expected))?);
    let first = &combined.native::<Vec<Value>>()?[0];
    assert!(
        model.fields(first)?[&MemberId::new("A", "x")]
            .native::<f64>()?
            .is_sign_negative()
    );
    Ok(())
}

#[test]
fn union_checks_the_final_list_without_losing_other_results() -> Result<(), Error> {
    let mut model = lists()?;
    let key = MemberId::new("limited", "items");
    let property = Property {
        inheritance: Inheritance::Union,
        check: Some(|v| {
            if v.native::<Vec<Value>>()?.len() > 1 {
                return Err(Error::Invalid("at most one item".into()));
            }
            Ok(())
        }),
        ..Property::new("Numbers")
    };
    model.declare(
        "limited",
        Entity {
            properties: [
                ("items".into(), property),
                ("count".into(), Property::new("Integer")),
            ]
            .into(),
            ..Entity::default()
        },
    )?;
    model.declare(
        "child",
        Entity {
            base: Some("limited".into()),
            ..Entity::default()
        },
    )?;
    let count = MemberId::new("limited", "count");
    model.assign("limited", &count, integer(4))?;
    model.assign("limited", &key, list(&model, &["1"])?)?;
    model.assign("child", &key, list(&model, &["1.0"])?)?;
    assert!(model.resolve("child")?.value(&key)?.is_some());
    model.assign("child", &key, list(&model, &["2"])?)?;
    let child = model.resolve("child")?;
    assert!(matches!(child.value(&key), Err(Error::Member { member, .. }) if member == key));
    assert_eq!(
        *child.value(&count)?.expect("other value").native::<i64>()?,
        4
    );
    model.restore("child", &key)?;
    assert!(model.resolve("child")?.value(&key)?.is_some());
    Ok(())
}

#[test]
fn defaults_are_requested_and_checked_in_property_scope() -> Result<(), Error> {
    let mut model = Model::new();
    model.register("Absent", Entity::default(), Record)?;
    model.declare(
        "test",
        Entity {
            properties: [
                (
                    "explicit".into(),
                    Property {
                        default: Some(integer(5)),
                        ..Property::new("Integer")
                    },
                ),
                ("intrinsic".into(), Property::new("Integer")),
                ("missing".into(), Property::new("Absent")),
                (
                    "positive".into(),
                    Property {
                        check: Some(|v| {
                            if *v.native::<i64>()? > 0 {
                                Ok(())
                            } else {
                                Err(Error::Invalid("positive only".into()))
                            }
                        }),
                        ..Property::new("Integer")
                    },
                ),
            ]
            .into(),
            ..Entity::default()
        },
    )?;
    for (name, expected) in [("explicit", 5), ("intrinsic", 0)] {
        let key = MemberId::new("test", name);
        assert!(model.equal(
            &model.default_for(&key)?.expect("default"),
            &integer(expected)
        )?);
        assert!(model.resolve("test")?.value(&key)?.is_none());
    }
    assert!(
        model
            .default_for(&MemberId::new("test", "missing"))?
            .is_none()
    );
    let key = MemberId::new("test", "positive");
    assert!(model.default_for(&key).is_err());
    assert!(model.assign("test", &key, integer(0)).is_err());
    Ok(())
}

#[test]
fn caller_results_preserve_inputs_absence_errors_and_empty_values() -> Result<(), Error> {
    let mut model = lists()?;
    model.declare(
        "facts",
        Entity {
            properties: [
                ("text".into(), Property::new("String")),
                ("flag".into(), Property::new("Boolean")),
                (
                    "count".into(),
                    Property {
                        default: Some(integer(9)),
                        check: Some(|value| {
                            if *value.native::<i64>()? > 10 {
                                return Err(Error::Invalid("count exceeds 10".into()));
                            }
                            Ok(())
                        }),
                        ..Property::new("Integer")
                    },
                ),
                ("items".into(), Property::new("Numbers")),
            ]
            .into(),
            ..Entity::default()
        },
    )?;
    let key = MemberId::new("facts", "count");
    model.assign("facts", &key, integer(4))?;
    let mut facts = model.resolve("facts")?;
    for (field, value) in [
        ("text", Value::new("String", String::new())),
        ("flag", Value::new("Boolean", false)),
        ("count", integer(0)),
        ("items", list(&model, &[])?),
    ] {
        let id = MemberId::new("facts", field);
        facts.supply(&id, Calculation::Provider, Ok(Some(value.clone())))?;
        assert!(model.equal(facts.value(&id)?.expect("present"), &value)?);
    }
    facts.supply(&key, Calculation::Formula, Ok(Some(integer(8))))?;
    assert_eq!(*facts.value(&key)?.expect("computed").native::<i64>()?, 8);
    assert_eq!(
        facts.property(&key)?.sources,
        [Source::Calculated(Calculation::Formula)]
    );
    for (origin, value) in [
        (Calculation::Provider, Value::new("Integer", false)),
        (Calculation::Provider, model.parse("String", "5")?),
        (Calculation::Formula, integer(11)),
    ] {
        facts.supply(&key, origin, Ok(Some(value)))?;
        assert!(matches!(facts.value(&key), Err(Error::Member { member, .. }) if member == key));
        let property = facts.property(&key)?;
        assert_eq!(property.sources, [Source::Calculated(origin)]);
        assert_eq!(*property.replacement.expect("raw").native::<i64>()?, 4);
        assert!(facts.value(&MemberId::new("facts", "flag"))?.is_some());
    }
    facts.supply(&key, Calculation::Formula, Ok(None))?;
    assert!(facts.value(&key)?.is_none());
    facts.supply(
        &key,
        Calculation::Formula,
        Err(Error::Invalid("division by zero".into())),
    )?;
    assert!(matches!(facts.value(&key),Err(Error::Invalid(reason)) if reason=="division by zero"));
    assert!(facts.value(&MemberId::new("facts", "flag"))?.is_some());
    assert_eq!(
        *facts
            .property(&key)?
            .replacement
            .expect("raw")
            .native::<i64>()?,
        4
    );
    assert_eq!(
        *model
            .resolve("facts")?
            .value(&key)?
            .expect("local")
            .native::<i64>()?,
        4
    );
    Ok(())
}

#[test]
fn child_defaults_merge_by_member_and_yield_to_local_values() -> Result<(), Error> {
    let mut model = Model::new();
    let priority = MemberId::new("note", "priority");
    let text = MemberId::new("note", "text");
    let flag = MemberId::new("note", "flag");
    model.declare(
        "note",
        Entity {
            properties: [
                ("priority".into(), Property::new("Integer")),
                (
                    "text".into(),
                    Property {
                        inheritance: Inheritance::Local,
                        ..Property::new("String")
                    },
                ),
                ("flag".into(), Property::new("Boolean")),
            ]
            .into(),
            ..Entity::default()
        },
    )?;
    model.assign("note", &priority, integer(1))?;
    model.declare(
        "first",
        Entity {
            children: [(
                "note".into(),
                [
                    (priority.clone(), integer(3)),
                    (text.clone(), Value::new("String", "start".to_owned())),
                    (flag.clone(), Value::new("Boolean", true)),
                ]
                .into(),
            )]
            .into(),
            ..Entity::default()
        },
    )?;
    model.declare(
        "second",
        Entity {
            children: [("note".into(), [(priority.clone(), integer(5))].into())].into(),
            ..Entity::default()
        },
    )?;
    model.declare(
        "parent",
        Entity {
            tags: vec!["first".into(), "second".into()],
            ..Entity::default()
        },
    )?;
    model.declare(
        "child",
        Entity {
            base: Some("note".into()),
            ..Entity::default()
        },
    )?;
    model.declare("other", Entity::default())?;
    let parent = model.resolve("parent")?;
    let scoped = &parent.children["note"];
    assert_eq!(scoped.contributors.len(), 2);
    assert!(model.resolve_child("other", scoped)?.properties.is_empty());
    let child = model.resolve_child("child", scoped)?;
    assert_eq!(
        *child.value(&priority)?.expect("priority").native::<i64>()?,
        5
    );
    assert_eq!(
        child.property(&priority)?.sources,
        [Source::ChildDefault("second")]
    );
    assert_eq!(
        child.property(&text)?.sources,
        [Source::ChildDefault("first")]
    );
    for (key, value) in [
        (priority, integer(0)),
        (text, Value::new("String", String::new())),
        (flag, Value::new("Boolean", false)),
    ] {
        model.assign("child", &key, value.clone())?;
        let parent = model.resolve("parent")?;
        let child = model.resolve_child("child", &parent.children["note"])?;
        assert!(model.equal(child.value(&key)?.expect("overridden"), &value)?);
        assert_eq!(child.property(&key)?.sources, [Source::Entity("child")]);
    }
    Ok(())
}

#[test]
fn a_second_grant_preserves_the_local_restriction_and_shared_precondition() -> Result<(), Error> {
    let mut model = Model::new();
    let grant = Action {
        name: "edit".into(),
        target: "title".into(),
    };
    let key = MemberId::new("shared", "title");
    model.declare(
        "shared",
        Entity {
            properties: [("title".into(), Property::new("String"))].into(),
            rules: [Rule {
                action: Some("edit".into()),
                name: "ready".into(),
            }]
            .into(),
            ..Entity::default()
        },
    )?;
    for tag in ["a", "b"] {
        model.declare(
            tag,
            Entity {
                base: Some("shared".into()),
                grants: [grant.clone()].into(),
                requirements: [key.clone()].into(),
                rules: [Rule {
                    action: None,
                    name: "progress".into(),
                }]
                .into(),
                ..Entity::default()
            },
        )?;
    }
    model.declare(
        "ticket",
        Entity {
            tags: vec!["a".into(), "b".into()],
            enabled: [(grant.clone(), false)].into(),
            ..Entity::default()
        },
    )?;
    let ticket = model.resolve("ticket")?;
    assert_eq!(ticket.actions.len(), 1);
    let choice = &ticket.actions[&grant];
    assert_eq!(choice.enabled, Some(false));
    assert_eq!(
        choice.grantors.iter().map(|v| v.owner).collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(ticket.requirements[&key], choice.grantors);
    assert_eq!(
        ticket
            .rules
            .iter()
            .map(|(visit, rule)| (visit.owner, rule.action.as_deref(), rule.name.as_str()))
            .collect::<Vec<_>>(),
        [
            ("shared", Some("edit"), "ready"),
            ("a", None, "progress"),
            ("b", None, "progress")
        ]
    );
    Ok(())
}
