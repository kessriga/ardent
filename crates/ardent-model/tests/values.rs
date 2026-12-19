use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ardent_model::{
    Entity, Error, Field, Fields, List, MemberId, Model, Property, Record, Value, ValueType,
};

fn catalog() -> Result<Model, Error> {
    catalog_with_person(Record)
}

fn catalog_with_person(person: impl ValueType) -> Result<Model, Error> {
    let mut model = Model::new();
    model.declare("person-property", Entity::default())?;
    model.declare("employee-property", Entity::default())?;
    model.declare("classified", Entity::default())?;
    model.register(
        "Person",
        Entity {
            fields: [(
                "name".into(),
                Field {
                    check: Some(|v| {
                        if v.native::<String>()?.is_empty() {
                            Err(Error::Invalid("empty name".into()))
                        } else {
                            Ok(())
                        }
                    }),
                    ..Field::required("String")
                },
            )]
            .into(),
            property_base: Some("person-property".into()),
            ..Entity::default()
        },
        person,
    )?;
    for (name, field) in [("Contactable", "email"), ("Taxpayer", "tax_id")] {
        model.register(
            name,
            Entity {
                fields: [(field.into(), Field::required("String"))].into(),
                ..Entity::default()
            },
            Record,
        )?;
    }
    model.register(
        "Employee",
        Entity {
            base: Some("Person".into()),
            tags: vec!["Contactable".into(), "Taxpayer".into(), "classified".into()],
            property_base: Some("employee-property".into()),
            fields: [("employee_id".into(), Field::required("Integer"))].into(),
            ..Entity::default()
        },
        Record,
    )?;
    model.register(
        "Manager",
        Entity {
            base: Some("Employee".into()),
            ..Entity::default()
        },
        Record,
    )?;
    model.declare(
        "issue",
        Entity {
            properties: ["Person", "Contactable", "Taxpayer", "Employee"]
                .map(|kind| (kind.into(), Property::new(kind)))
                .into(),
            ..Entity::default()
        },
    )?;
    model.declare(
        "ticket",
        Entity {
            base: Some("issue".into()),
            ..Entity::default()
        },
    )?;
    Ok(model)
}

fn employee(name: &str, id: i64) -> Fields {
    [
        (
            MemberId::new("Person", "name"),
            Value::new("String", name.to_owned()),
        ),
        (
            MemberId::new("Contactable", "email"),
            Value::new("String", "ada@example.org".to_owned()),
        ),
        (
            MemberId::new("Taxpayer", "tax_id"),
            Value::new("String", "A1".to_owned()),
        ),
        (
            MemberId::new("Employee", "employee_id"),
            Value::new("Integer", id),
        ),
    ]
    .into()
}

#[test]
fn checked_native_access_and_builtin_types() -> Result<(), Error> {
    let mut model = Model::new();
    assert!(matches!(
        model.register("Number", Entity::default(), Record),
        Err(Error::Duplicate(_))
    ));
    assert!(model.parse("Number", "NaN").is_err());
    let one = model.parse("Number", "1")?;
    assert_eq!(*one.native::<f64>()?, 1.0);
    assert!(one.native::<i64>().is_err());
    assert!(model.equal(&one, &model.parse("Number", "1.0")?)?);
    assert!(!model.equal(&one, &model.parse("Integer", "1")?)?);
    for (kind, text) in [
        ("Integer", "-7"),
        ("Number", "1.5"),
        ("String", ""),
        ("Boolean", "false"),
    ] {
        let v = model.parse(kind, text)?;
        assert_eq!(model.format(&v)?, text);
    }
    Ok(())
}

struct Text(usize);

impl ValueType for Text {
    type Repr = String;

    fn parse(&self, _: &Model, text: &str) -> Result<String, Error> {
        Ok(text.into())
    }
    fn format(&self, _: &Model, value: &String) -> Result<String, Error> {
        Ok(value.clone())
    }
    fn equal(&self, _: &Model, a: &String, b: &String) -> Result<bool, Error> {
        Ok(a == b)
    }
    fn validate(&self, value: &String) -> Result<(), Error> {
        if value.len() < self.0 {
            return Err(Error::Invalid("too short".into()));
        }
        Ok(())
    }
}

#[test]
fn native_subtypes_keep_constraints_through_bases_and_tags() -> Result<(), Error> {
    let mut model = Model::new();
    model.register("Nonempty", Entity::default(), Text(1))?;
    model.declare(
        "Named",
        Entity {
            tags: vec!["Nonempty".into()],
            ..Entity::default()
        },
    )?;
    model.register(
        "Name",
        Entity {
            base: Some("Named".into()),
            ..Entity::default()
        },
        Text(0),
    )?;
    let key = MemberId::new("person", "name");
    model.declare(
        "person",
        Entity {
            properties: [("name".into(), Property::new("Nonempty"))].into(),
            ..Entity::default()
        },
    )?;
    model.assign("person", &key, model.parse("Name", "Ada")?)?;
    let empty = Value::new("Name", String::new());
    assert!(matches!(
        model.validate("Name", &empty),
        Err(Error::Invalid(_))
    ));
    assert!(model.encode(&key, &empty).is_err());
    assert!(model.assign("person", &key, empty).is_err());
    assert_eq!(
        model
            .resolve("person")?
            .value(&key)?
            .expect("name")
            .native::<String>()?,
        "Ada"
    );
    Ok(())
}

#[derive(Default)]
struct Person(Arc<AtomicUsize>);

impl ValueType for Person {
    type Repr = String;

    fn parse(&self, _: &Model, name: &str) -> Result<String, Error> {
        Ok(name.into())
    }

    fn format(&self, _: &Model, name: &String) -> Result<String, Error> {
        Ok(name.clone())
    }

    fn equal(&self, _: &Model, a: &String, b: &String) -> Result<bool, Error> {
        Ok(a == b)
    }

    fn fields(&self, name: &String) -> Result<Fields, Error> {
        Ok([(
            MemberId::new("Person", "name"),
            Value::new("String", name.clone()),
        )]
        .into())
    }

    fn replace_fields(&self, fields: Fields) -> Result<String, Error> {
        self.0.fetch_add(1, Ordering::Relaxed);
        let key = MemberId::new("Person", "name");
        fields
            .get(&key)
            .ok_or(Error::Required(key))?
            .native::<String>()
            .cloned()
    }

    fn validate(&self, name: &String) -> Result<(), Error> {
        if name.trim().is_empty() {
            return Err(Error::Invalid("blank name".into()));
        }
        Ok(())
    }

    fn validate_subtype(&self, model: &Model, value: &Value) -> Result<(), Error> {
        let key = MemberId::new("Person", "name");
        let fields = model.fields(value)?;
        let name = fields.get(&key).ok_or(Error::Required(key))?;
        self.validate(name.native()?)
    }
}

#[test]
fn native_edits_check_the_field_before_and_after_reconstruction() -> Result<(), Error> {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut model = catalog_with_person(Person(calls.clone()))?;
    model.register(
        "Name",
        Entity {
            base: Some("String".into()),
            ..Entity::default()
        },
        Text(1),
    )?;
    let key = MemberId::new("issue", "Person");
    let name = MemberId::new("Person", "name");
    let ada = model.parse("Person", "Ada")?;
    model.assign("issue", &key, ada.clone())?;
    model.declare(
        "parent",
        Entity {
            children: [("note".into(), [(key.clone(), ada.clone())].into())].into(),
            ..Entity::default()
        },
    )?;
    for (change, calls_per_edit) in [
        (Some(model.parse("Person", "Eve")?), 0),
        (Some(Value::new("Unknown", String::from("Eve"))), 0),
        (Some(model.parse("String", "")?), 0),
        (None, 0),
        // Name is valid, but Person loses its concrete type during reconstruction.
        (Some(model.parse("Name", "Eve")?), 1),
    ] {
        assert!(
            model
                .edit_field("ticket", &key, &name, change.clone())
                .is_err()
        );
        assert_eq!(calls.swap(0, Ordering::Relaxed), calls_per_edit);
        assert!(
            model
                .edit_child_field("parent", "note", "ticket", &key, &name, change)
                .is_err()
        );
        assert_eq!(calls.swap(0, Ordering::Relaxed), calls_per_edit);
        let ticket = model.resolve("ticket")?;
        assert!(ticket.property(&key)?.local.is_none());
        assert!(model.equal(ticket.value(&key)?.expect("inherited person"), &ada)?);
    }
    model.edit_field("ticket", &key, &name, Some(model.parse("String", "Eve")?))?;
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        model
            .resolve("ticket")?
            .value(&key)?
            .expect("local person")
            .native::<String>()?,
        "Eve"
    );
    Ok(())
}

#[test]
fn record_edits_retain_the_fields_concrete_subtype_after_decoding() -> Result<(), Error> {
    let mut model = catalog()?;
    model.register(
        "Name",
        Entity {
            base: Some("String".into()),
            ..Entity::default()
        },
        Text(1),
    )?;
    let key = MemberId::new("issue", "Person");
    let name = MemberId::new("Person", "name");
    let eve = model.parse("Name", "Eve")?;
    model.assign("issue", &key, Value::new("Employee", employee("Ada", 42)))?;
    model.edit_field("ticket", &key, &name, Some(eve.clone()))?;
    let ticket = model.resolve("ticket")?;
    let edited = ticket.value(&key)?.expect("employee");
    let (_, decoded) = model.decode(&model.encode(&key, edited)?)?;
    assert!(model.equal(&model.fields(&decoded)?[&name], &eve)?);
    Ok(())
}

#[test]
fn native_person_checks_an_employee_through_its_inherited_fields() -> Result<(), Error> {
    let mut model = catalog_with_person(Person::default())?;
    let key = MemberId::new("issue", "Person");
    let ada = Value::new("Employee", employee("Ada", 42));
    model.assign("ticket", &key, ada.clone())?;
    let blank = Value::new("Employee", employee(" ", 43));
    assert!(matches!(
        model.assign("ticket", &key, blank),
        Err(Error::Member { source, .. }) if matches!(*source, Error::Invalid(ref reason) if reason == "blank name")
    ));
    let ticket = model.resolve("ticket")?;
    assert!(model.equal(ticket.value(&key)?.expect("employee"), &ada)?);
    Ok(())
}

#[test]
fn empty_properties_validate_the_type_hierarchy_after_registration() -> Result<(), Error> {
    let mut model = Model::new();
    model.declare(
        "issue",
        Entity {
            properties: [("owner".into(), Property::new("Employee"))].into(),
            ..Entity::default()
        },
    )?;
    model.register(
        "Employee",
        Entity {
            base: Some("Person".into()),
            ..Entity::default()
        },
        Record,
    )?;
    assert!(matches!(model.resolve("issue"), Err(Error::Unknown(name)) if name == "Person"));
    model.register(
        "Person",
        Entity {
            tags: vec!["Employee".into()],
            ..Entity::default()
        },
        Record,
    )?;
    assert!(matches!(model.resolve("issue"), Err(Error::Cycle(_))));

    let mut model = Model::new();
    model.register(
        "Pending",
        Entity {
            base: Some("Pending".into()),
            ..Entity::default()
        },
        Record,
    )?;
    model.declare(
        "issue",
        Entity {
            properties: [("owner".into(), Property::new("Pending"))].into(),
            ..Entity::default()
        },
    )?;
    assert!(matches!(model.resolve("issue"), Err(Error::Cycle(_))));
    Ok(())
}

#[test]
fn empty_values_still_check_nested_prototypes() -> Result<(), Error> {
    let mut model = Model::new();
    model.register(
        "Person",
        Entity {
            base: Some("Parent".into()),
            ..Entity::default()
        },
        Record,
    )?;
    model.register(
        "People",
        Entity::default(),
        List {
            item: "Person".into(),
        },
    )?;
    model.register(
        "Note",
        Entity {
            fields: [("author".into(), Field::optional("Person"))].into(),
            ..Entity::default()
        },
        Record,
    )?;
    for (receiver, kind) in [("people", "People"), ("note", "Note")] {
        model.declare(
            receiver,
            Entity {
                properties: [("value".into(), Property::new(kind))].into(),
                ..Entity::default()
            },
        )?;
        assert!(
            matches!(model.field_declarations(kind), Err(Error::Unknown(name)) if name == "Parent")
        );
    }
    model.declare(
        "Parent",
        Entity {
            tags: vec!["Person".into()],
            ..Entity::default()
        },
    )?;
    for (receiver, value) in [
        ("people", Value::new("People", Vec::<Value>::new())),
        ("note", Value::new("Note", Fields::new())),
    ] {
        assert!(matches!(model.resolve(receiver), Err(Error::Cycle(_))));
        assert!(matches!(model.format(&value), Err(Error::Cycle(_))));
        assert!(
            model
                .assign(receiver, &MemberId::new(receiver, "value"), value)
                .is_err()
        );
    }
    Ok(())
}

#[test]
fn list_subtypes_preserve_all_inherited_item_constraints() -> Result<(), Error> {
    let mut model = catalog()?;
    model.register(
        "People",
        Entity::default(),
        List {
            item: "Person".into(),
        },
    )?;
    model.register(
        "Contacts",
        Entity::default(),
        List {
            item: "Contactable".into(),
        },
    )?;
    let subtype = Entity {
        base: Some("People".into()),
        tags: vec!["Contacts".into()],
        ..Entity::default()
    };
    model.register(
        "Employees",
        subtype.clone(),
        List {
            item: "Employee".into(),
        },
    )?;
    model.register(
        "Names",
        subtype.clone(),
        List {
            item: "String".into(),
        },
    )?;
    model.register(
        "PeopleOnly",
        subtype.clone(),
        List {
            item: "Person".into(),
        },
    )?;
    model.register("Scalar", subtype, Record)?;
    let staff = Value::new(
        "Employees",
        vec![Value::new("Employee", employee("Ada", 42))],
    );
    model.validate("People", &staff)?;
    model.validate("Contacts", &staff)?;
    for kind in ["Names", "PeopleOnly", "Scalar"] {
        assert!(matches!(
            model.field_declarations(kind),
            Err(Error::Incompatible { .. })
        ));
    }
    let names = Value::new("Names", vec![Value::new("String", "Ada".to_owned())]);
    assert!(matches!(
        model.validate("People", &names),
        Err(Error::Incompatible { .. })
    ));
    Ok(())
}

fn catalog_with_badge_counter() -> Result<(Model, Arc<AtomicUsize>), Error> {
    struct Badge(Arc<AtomicUsize>);

    impl ValueType for Badge {
        type Repr = String;

        fn item_type(&self) -> Option<&str> {
            self.0.fetch_add(1, Ordering::Relaxed);
            None
        }
        fn parse(&self, _: &Model, text: &str) -> Result<String, Error> {
            Ok(text.into())
        }
        fn format(&self, _: &Model, value: &String) -> Result<String, Error> {
            Ok(value.clone())
        }
        fn equal(&self, _: &Model, a: &String, b: &String) -> Result<bool, Error> {
            Ok(a == b)
        }
    }

    let mut model = catalog()?;
    let checks = Arc::new(AtomicUsize::new(0));
    model.register("Badge", Entity::default(), Badge(checks.clone()))?;
    model.register(
        "Member",
        Entity {
            base: Some("Employee".into()),
            fields: [("badge".into(), Field::optional("Badge"))].into(),
            ..Entity::default()
        },
        Record,
    )?;
    model.register(
        "People",
        Entity::default(),
        List {
            item: "Person".into(),
        },
    )?;
    Ok((model, checks))
}

#[test]
fn repeated_subtypes_share_declaration_checks_but_validate_every_value() -> Result<(), Error> {
    let (model, checks) = catalog_with_badge_counter()?;
    let mut people = vec![Value::new("Member", employee("Ada", 42)); 500];
    model.validate("People", &Value::new("People", people.clone()))?;
    assert_eq!(checks.load(Ordering::Relaxed), 1);
    people.push(Value::new("Member", employee("", 43)));
    assert!(matches!(
        model.validate("People", &Value::new("People", people)),
        Err(Error::Member { member, .. }) if member == MemberId::new("Person", "name")
    ));
    assert_eq!(checks.load(Ordering::Relaxed), 2);
    Ok(())
}

#[test]
fn resolution_shares_type_checks_but_checks_each_property() -> Result<(), Error> {
    let (mut model, checks) = catalog_with_badge_counter()?;
    let ada = Value::new("Member", employee("Ada", 42));
    let member = Property {
        default: Some(ada.clone()),
        ..Property::new("Member")
    };
    model.declare(
        "team",
        Entity {
            properties: (0..500)
                .map(|i| (format!("role{i}"), member.clone()))
                .collect(),
            ..Entity::default()
        },
    )?;
    let key = MemberId::new("team", "role0");
    model.assign("team", &key, ada)?;
    checks.store(0, Ordering::Relaxed);
    assert!(model.resolve("team")?.value(&key)?.is_some());
    assert_eq!(checks.load(Ordering::Relaxed), 1);

    model.declare(
        "project",
        Entity {
            base: Some("team".into()),
            properties: [(
                "lead".into(),
                Property {
                    check: Some(|_| Err(Error::Invalid("ineligible".into()))),
                    ..member
                },
            )]
            .into(),
            ..Entity::default()
        },
    )?;
    assert!(
        matches!(model.resolve("project"), Err(Error::Member { member, .. })
        if member == MemberId::new("project", "lead"))
    );
    assert_eq!(checks.load(Ordering::Relaxed), 2);
    Ok(())
}

#[test]
fn a_list_item_must_satisfy_even_the_last_inherited_constraint() -> Result<(), Error> {
    let mut model = Model::new();
    let mut person = Entity::default();
    let mut staff = Entity::default();
    for i in 0..128 {
        let role = format!("Role{i}");
        let group = format!("Group{i}");
        model.register(&role, Entity::default(), Record)?;
        model.register(&group, Entity::default(), List { item: role.clone() })?;
        person.tags.push(role);
        staff.tags.push(group);
    }
    model.register("Employee", person.clone(), Record)?;
    model.register(
        "Staff",
        staff.clone(),
        List {
            item: "Employee".into(),
        },
    )?;
    model.validate("Staff", &Value::new("Staff", Vec::<Value>::new()))?;

    person.tags.pop();
    model.register("Trainee", person, Record)?;
    model.register(
        "Trainees",
        staff,
        List {
            item: "Trainee".into(),
        },
    )?;
    assert!(matches!(model.field_declarations("Trainees"),
        Err(Error::Incompatible {expected, actual}) if expected == "Group127" && actual == "Trainees"));
    Ok(())
}

#[test]
fn a_narrower_list_cannot_repair_an_invalid_ancestor() -> Result<(), Error> {
    let mut model = catalog()?;
    model.register(
        "People",
        Entity::default(),
        List {
            item: "Person".into(),
        },
    )?;
    model.declare(
        "Group",
        Entity {
            tags: vec!["People".into()],
            ..Entity::default()
        },
    )?;
    for (name, base, item) in [
        ("Contacts", "Group", "Contactable"),
        ("Staff", "Contacts", "Employee"),
    ] {
        model.register(
            name,
            Entity {
                base: Some(base.into()),
                ..Entity::default()
            },
            List { item: item.into() },
        )?;
    }
    let key = MemberId::new("office", "team");
    model.declare(
        "office",
        Entity {
            properties: [("team".into(), Property::new("People"))].into(),
            ..Entity::default()
        },
    )?;
    for kind in ["Contacts", "Staff"] {
        assert!(matches!(model.field_declarations(kind),
            Err(Error::Incompatible {expected, actual}) if expected == "People" && actual == "Contacts"));
    }
    assert!(model.is_assignable("Contacts", "Staff").is_err());
    for items in [vec![], vec![Value::new("Employee", employee("Ada", 42))]] {
        let staff = Value::new("Staff", items);
        assert!(model.assign("office", &key, staff.clone()).is_err());
        assert!(model.encode(&key, &staff).is_err());
    }
    assert!(model.resolve("office")?.value(&key)?.is_none());
    Ok(())
}

#[test]
fn nominal_assignment_checks_every_constraint_and_preserves_the_prototype() -> Result<(), Error> {
    let mut model = catalog()?;
    let fields = employee("Ada", 42);
    for kind in ["Person", "Contactable", "Taxpayer", "Employee"] {
        let key = MemberId::new("issue", kind);
        model.assign("ticket", &key, Value::new("Employee", fields.clone()))?;
        assert_eq!(
            model
                .resolve("ticket")?
                .value(&key)?
                .expect("assigned")
                .kind(),
            "Employee"
        );
    }
    let key = MemberId::new("issue", "Person");
    assert_eq!(
        model.resolve("ticket")?.property(&key)?.prototype,
        Some("person-property")
    );
    assert!(model.is_assignable("Contactable", "Manager")?);
    model.assign(
        "ticket",
        &MemberId::new("issue", "Contactable"),
        Value::new("Manager", fields.clone()),
    )?;
    assert!(!model.is_assignable("Employee", "Person")?);
    let name = MemberId::new("Person", "name");
    let plain = Fields::from([(name.clone(), fields[&name].clone())]);
    assert!(
        model
            .assign(
                "ticket",
                &MemberId::new("issue", "Employee"),
                Value::new("Person", plain)
            )
            .is_err()
    );
    for field in [
        name,
        MemberId::new("Employee", "employee_id"),
        MemberId::new("Contactable", "email"),
    ] {
        let mut bad = fields.clone();
        bad.remove(&field);
        let err = model
            .assign("ticket", &key, Value::new("Employee", bad))
            .expect_err("missing field");
        assert!(err.to_string().contains(&field.to_string()));
    }
    assert!(
        model
            .assign("ticket", &key, Value::new("Employee", employee("", 43)))
            .is_err()
    );
    let mut bad = fields.clone();
    bad.insert(
        MemberId::new("Employee", "employee_id"),
        Value::new("String", "42".to_owned()),
    );
    assert!(
        model
            .assign("ticket", &key, Value::new("Employee", bad))
            .is_err()
    );
    assert!(model.equal(
        model.resolve("ticket")?.value(&key)?.expect("original"),
        &Value::new("Employee", fields)
    )?);
    Ok(())
}

#[test]
fn ordinary_tags_and_structurally_identical_records_do_not_confer_compatibility()
-> Result<(), Error> {
    let mut model = catalog()?;
    model.declare(
        "invalid",
        Entity {
            properties: [("p".into(), Property::new("classified"))].into(),
            ..Entity::default()
        },
    )?;
    assert!(matches!(
        model.resolve("invalid"),
        Err(Error::UnknownType(_))
    ));
    model.register(
        "Other",
        Entity {
            fields: [("name".into(), Field::required("String"))].into(),
            ..Entity::default()
        },
        Record,
    )?;
    let fields = Fields::from([(
        MemberId::new("Other", "name"),
        Value::new("String", "Ada".to_owned()),
    )]);
    let other = Value::new("Other", fields);
    model.validate("Other", &other)?;
    assert!(matches!(
        model.validate("Person", &other),
        Err(Error::Incompatible { .. })
    ));
    Ok(())
}

#[test]
fn repeated_ancestor_fields_appear_once_and_unrelated_names_stay_distinct() -> Result<(), Error> {
    let mut model = catalog()?;
    model.register(
        "Customer",
        Entity {
            tags: vec!["Person".into()],
            fields: [("name".into(), Field::optional("String"))].into(),
            ..Entity::default()
        },
        Record,
    )?;
    model.register(
        "Both",
        Entity {
            base: Some("Employee".into()),
            tags: vec!["Customer".into()],
            ..Entity::default()
        },
        Record,
    )?;
    let fields = model.field_declarations("Both")?;
    assert_eq!(fields.len(), 5);
    assert!(fields[&MemberId::new("Person", "name")].required);
    assert!(!fields[&MemberId::new("Customer", "name")].required);
    Ok(())
}

#[test]
fn a_native_vector_uses_its_own_codec() -> Result<(), Error> {
    struct Chain;

    impl ValueType for Chain {
        type Repr = Vec<Value>;

        fn parse(&self, _: &Model, text: &str) -> Result<Vec<Value>, Error> {
            let depth = text
                .parse::<u8>()
                .map_err(|_| Error::Invalid(text.into()))?;
            let mut chain = Vec::<Value>::new();
            for _ in 1..depth {
                chain = vec![Value::new("Chain", chain)];
            }
            Ok(chain)
        }
        fn format(&self, _: &Model, value: &Vec<Value>) -> Result<String, Error> {
            let mut depth = 1;
            let mut current = value;
            while let Some(next) = current.first() {
                depth += 1;
                current = next.native()?;
            }
            Ok(depth.to_string())
        }
        fn equal(&self, model: &Model, a: &Vec<Value>, b: &Vec<Value>) -> Result<bool, Error> {
            Ok(self.format(model, a)? == self.format(model, b)?)
        }
    }

    let mut model = Model::new();
    model.register("Chain", Entity::default(), Chain)?;
    model.declare(
        "root",
        Entity {
            properties: [("path".into(), Property::new("Chain"))].into(),
            ..Entity::default()
        },
    )?;
    let key = MemberId::new("root", "path");
    for depth in ["31", "32", "42", "43"] {
        let value = model.parse("Chain", depth)?;
        let bytes = model.encode(&key, &value)?;
        let (_, decoded) = model.decode(&bytes)?;
        assert_eq!(model.format(&decoded)?, depth);
    }
    let malformed = br#"{"member":{"owner":"root","name":"path"},"declared":"Chain","value":{"kind":"Chain","payload":{"Items":[]}}}"#;
    assert!(matches!(
        model.decode(malformed),
        Err(Error::Representation(_))
    ));
    Ok(())
}

#[test]
fn nested_values_round_trip_up_to_the_same_limit_for_both_encodings() -> Result<(), Error> {
    let mut model = Model::new();
    model.register(
        "Relative",
        Entity {
            fields: [("parent".into(), Field::optional("Relative"))].into(),
            ..Entity::default()
        },
        Record,
    )?;
    let key = MemberId::new("person", "relative");
    model.declare(
        "person",
        Entity {
            properties: [("relative".into(), Property::new("Relative"))].into(),
            ..Entity::default()
        },
    )?;
    let mut value = Value::new("Relative", Fields::new());
    for depth in 1..=33 {
        if (30..=31).contains(&depth) {
            let (_, decoded) = model.decode(&model.encode(&key, &value)?)?;
            let parsed = model.parse("Relative", &model.format(&value)?)?;
            assert!(model.equal(&decoded, &value)?);
            assert!(model.equal(&parsed, &value)?);
        } else if depth > 31 {
            assert!(model.encode(&key, &value).is_err());
            assert!(model.format(&value).is_err());
            assert!(model.equal(&value, &value).is_err());
        }
        value = Value::new(
            "Relative",
            Fields::from([(MemberId::new("Relative", "parent"), value)]),
        );
    }
    Ok(())
}

#[test]
fn equality_checks_both_inputs_even_when_the_types_differ() -> Result<(), Error> {
    let model = catalog()?;
    let missing_name = Value::new("Person", Fields::new());
    let other = model.parse("String", "Ada")?;
    for (a, b) in [
        (&missing_name, &other),
        (&other, &missing_name),
        (&missing_name, &missing_name),
    ] {
        assert!(
            matches!(model.equal(a, b), Err(Error::Required(key)) if key == MemberId::new("Person", "name"))
        );
    }
    Ok(())
}

#[test]
fn decoding_rechecks_all_names_types_and_fields() -> Result<(), Error> {
    let model = catalog()?;
    let key = MemberId::new("issue", "Person");
    let original = Value::new("Employee", employee("Ada", 42));
    let bytes = model.encode(&key, &original)?;
    let other = catalog()?;
    let (member, value) = other.decode(&bytes)?;
    assert_eq!(member, key);
    assert_eq!(value.kind(), "Employee");
    assert_eq!(
        other.resolve("issue")?.property(&key)?.declaration.kind,
        "Person"
    );
    assert!(model.equal(&value, &original)?);
    assert!(model.equal(&value, &model.parse("Employee", &model.format(&value)?)?)?);
    let text = std::str::from_utf8(&bytes).expect("JSON");
    for (from, to) in [
        ("Employee", "Unknown"),
        ("Employee", "Taxpayer"),
        ("42", "bad"),
        ("employee_id", "bad"),
        ("Person", "Employee"),
    ] {
        assert!(
            model.decode(text.replacen(from, to, 1).as_bytes()).is_err(),
            "{from} -> {to}"
        );
    }
    assert!(model.decode(&bytes[..bytes.len() - 1]).is_err());
    Ok(())
}

#[test]
fn child_edits_copy_the_scoped_default_and_keep_other_fields() -> Result<(), Error> {
    let mut model = catalog()?;
    let key = MemberId::new("issue", "Person");
    let name = MemberId::new("Person", "name");
    let ada = Value::new("Employee", employee("Ada", 42));
    model.declare(
        "parent",
        Entity {
            children: [("note".into(), [(key.clone(), ada.clone())].into())].into(),
            ..Entity::default()
        },
    )?;
    for inherited in [false, true] {
        if inherited {
            model.assign("issue", &key, Value::new("Employee", employee("John", 7)))?;
        }
        let read = |model: &Model| -> Result<Value, Error> {
            let parent = model.resolve("parent")?;
            let child = model.resolve_child("ticket", &parent.children["note"])?;
            Ok(child.value(&key)?.expect("scoped owner").clone())
        };
        assert!(model.equal(&read(&model)?, &ada)?);
        assert!(
            model
                .edit_child_field("parent", "note", "ticket", &key, &name, None)
                .is_err()
        );
        assert!(model.resolve("ticket")?.property(&key)?.local.is_none());
        model.edit_child_field(
            "parent",
            "note",
            "ticket",
            &key,
            &name,
            Some(Value::new("String", "Eve".to_owned())),
        )?;
        assert!(model.equal(&read(&model)?, &Value::new("Employee", employee("Eve", 42)))?);
        model.restore("ticket", &key)?;
        assert!(model.equal(&read(&model)?, &ada)?);
    }
    Ok(())
}

#[test]
fn an_edit_copies_the_whole_employee_and_restore_exposes_the_current_ancestor() -> Result<(), Error>
{
    let mut model = catalog()?;
    let key = MemberId::new("issue", "Person");
    let name = MemberId::new("Person", "name");
    let id = MemberId::new("Employee", "employee_id");
    model.assign("issue", &key, Value::new("Employee", employee("Ada", 42)))?;
    model.edit_field(
        "ticket",
        &key,
        &name,
        Some(Value::new("String", "Eve".to_owned())),
    )?;
    model.edit_field("issue", &key, &id, Some(Value::new("Integer", 43_i64)))?;
    assert!(model.edit_field("ticket", &key, &id, None).is_err());
    let check = |model: &Model, receiver: &str, name: &str, id| -> Result<(), Error> {
        let expected = Value::new("Employee", employee(name, id));
        assert!(model.equal(
            model.resolve(receiver)?.value(&key)?.expect("employee"),
            &expected
        )?);
        Ok(())
    };
    check(&model, "ticket", "Eve", 42)?;
    check(&model, "issue", "Ada", 43)?;
    model.restore("ticket", &key)?;
    check(&model, "ticket", "Ada", 43)
}
