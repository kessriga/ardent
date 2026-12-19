//! Run with `cargo run -p ardent-model --example ticket`.
use ardent_model::{
    Action, Calculation, Entity, Error, Field, Fields, MemberId, Model, Property, Record,
    ResolvedInstance, Source, Value, ValueType,
};

#[derive(Debug, PartialEq)]
struct Money {
    amount: i64,
    currency: String,
}

struct CurrencyAmount;

impl ValueType for CurrencyAmount {
    type Repr = Money;

    fn parse(&self, _: &Model, text: &str) -> Result<Money, Error> {
        let (amount, currency) = text
            .split_once(' ')
            .ok_or_else(|| Error::Invalid(text.into()))?;
        Ok(Money {
            amount: amount.parse().map_err(|_| Error::Invalid(text.into()))?,
            currency: currency.into(),
        })
    }

    fn validate(&self, money: &Money) -> Result<(), Error> {
        if money.currency.len() != 3 || !money.currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(Error::Invalid(money.currency.clone()));
        }
        Ok(())
    }

    fn format(&self, _: &Model, money: &Money) -> Result<String, Error> {
        Ok(format!("{} {}", money.amount, money.currency))
    }

    fn equal(&self, _: &Model, a: &Money, b: &Money) -> Result<bool, Error> {
        Ok(a == b)
    }

    fn fields(&self, money: &Money) -> Result<Fields, Error> {
        Ok([
            (MemberId::new("Money", "amount"), integer(money.amount)),
            (MemberId::new("Money", "currency"), text(&money.currency)),
        ]
        .into())
    }
}

fn text(value: &str) -> Value {
    Value::new("String", value.to_owned())
}

fn integer(value: i64) -> Value {
    Value::new("Integer", value)
}

fn register_types(model: &mut Model) -> Result<(), Error> {
    let money = Entity {
        fields: [
            ("amount".into(), Field::required("Integer")),
            ("currency".into(), Field::required("String")),
        ]
        .into(),
        ..Entity::default()
    };
    model.register("Money", money, CurrencyAmount)?;
    for (kind, field) in [
        ("Person", "name"),
        ("Contactable", "email"),
        ("Taxpayer", "tax_id"),
    ] {
        model.register(
            kind,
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
            tags: vec!["Contactable".into(), "Taxpayer".into()],
            fields: [("employee_id".into(), Field::required("Integer"))].into(),
            ..Entity::default()
        },
        Record,
    )
}

fn declare_ticket(model: &mut Model, action: &Action, priority: &MemberId) -> Result<(), Error> {
    model.declare(
        "issue",
        Entity {
            properties: [
                ("priority".into(), Property::new("Integer")),
                ("budget".into(), Property::new("Money")),
                ("assignee".into(), Property::new("Person")),
            ]
            .into(),
            ..Entity::default()
        },
    )?;
    model.assign(
        "issue",
        &MemberId::new("issue", "budget"),
        model.parse("Money", "25 USD")?,
    )?;
    for (tag, number) in [("urgent", 3), ("review", 5)] {
        let mut entity = Entity {
            base: Some("issue".into()),
            grants: [action.clone()].into(),
            children: [("note".into(), [(priority.clone(), integer(number))].into())].into(),
            ..Entity::default()
        };
        if tag == "review" {
            entity
                .properties
                .insert("priority".into(), Property::new("Integer"));
        }
        model.declare(tag, entity)?;
        model.assign(tag, priority, integer(number))?;
    }
    model.assign("review", &MemberId::new("review", "priority"), integer(2))?;
    model.declare(
        "note",
        Entity {
            base: Some("issue".into()),
            ..Entity::default()
        },
    )?;
    model.declare(
        "ticket",
        Entity {
            tags: vec!["urgent".into(), "review".into()],
            enabled: [(action.clone(), false)].into(),
            ..Entity::default()
        },
    )
}

fn read<'a>(instance: &'a ResolvedInstance<'_>, key: &MemberId) -> Result<&'a Value, Error> {
    instance
        .value(key)?
        .ok_or_else(|| Error::Invalid(format!("{key} is absent")))
}

fn inspect_ticket(model: &mut Model, action: &Action, priority: &MemberId) -> Result<(), Error> {
    let mut ticket = model.resolve("ticket")?;
    let property = ticket.property(priority)?;
    assert_eq!(property.route.owner, "issue");
    assert_eq!(property.route.via, "urgent");
    assert_eq!(property.sources, [Source::Entity("review")]);
    assert_eq!(*read(&ticket, priority)?.native::<i64>()?, 5);
    assert_eq!(
        *read(&ticket, &MemberId::new("review", "priority"))?.native::<i64>()?,
        2
    );
    println!("issue.priority = 5 from review, first reached via urgent. review.priority = 2");
    let choice = &ticket.actions[action];
    assert_eq!(choice.enabled, Some(false));
    assert_eq!(
        choice.grantors.iter().map(|g| g.owner).collect::<Vec<_>>(),
        ["urgent", "review"]
    );
    println!("edit is disabled locally. Both urgent and review grant it.");
    let child = model.resolve_child("note", &ticket.children["note"])?;
    assert_eq!(
        child.property(priority)?.sources,
        [Source::ChildDefault("review")]
    );
    assert_eq!(*read(&child, priority)?.native::<i64>()?, 5);
    ticket.supply(priority, Calculation::Formula, Ok(Some(integer(10))))?;
    assert_eq!(
        ticket.property(priority)?.sources,
        [Source::Calculated(Calculation::Formula)]
    );
    assert_eq!(*read(&ticket, priority)?.native::<i64>()?, 10);
    println!("The supplied formula gives 10. Its replacement input stays 5.");
    assert_eq!(
        *ticket
            .property(priority)?
            .replacement
            .expect("input")
            .native::<i64>()?,
        5
    );
    model.assign("note", priority, integer(0))?;
    model.assign("ticket", priority, integer(0))?;
    let ticket = model.resolve("ticket")?;
    let child = model.resolve_child("note", &ticket.children["note"])?;
    assert_eq!(*read(&child, priority)?.native::<i64>()?, 0);
    assert_eq!(ticket.property(priority)?.route.via, "urgent");
    assert_eq!(
        ticket.property(priority)?.sources,
        [Source::Entity("ticket")]
    );
    println!("note inherits 5 from review until its local priority overrides it with 0.");
    model.restore("ticket", priority)?;
    assert_eq!(
        *read(&model.resolve("ticket")?, priority)?.native::<i64>()?,
        5
    );
    Ok(())
}

fn inspect_values(model: &mut Model) -> Result<(), Error> {
    let ticket = model.resolve("ticket")?;
    let budget = read(&ticket, &MemberId::new("issue", "budget"))?;
    let money = budget.native::<Money>()?;
    assert_eq!((money.amount, money.currency.as_str()), (25, "USD"));
    assert_eq!(model.fields(budget)?.len(), 2);
    assert!(model.equal(budget, &model.parse("Money", &model.format(budget)?)?)?);
    assert!(!model.equal(budget, &model.parse("Money", "25 EUR")?)?);
    assert!(model.parse("Money", "25 US").is_err());
    println!("Inherited budget = {} {}", money.amount, money.currency);

    let assignee = MemberId::new("issue", "assignee");
    let employee = Value::new(
        "Employee",
        Fields::from([
            (MemberId::new("Person", "name"), text("Ada")),
            (MemberId::new("Employee", "employee_id"), integer(42)),
            (
                MemberId::new("Contactable", "email"),
                text("ada@example.org"),
            ),
            (MemberId::new("Taxpayer", "tax_id"), text("A1")),
        ]),
    );
    model.assign("ticket", &assignee, employee)?;
    let ticket = model.resolve("ticket")?;
    let bytes = model.encode(&assignee, read(&ticket, &assignee)?)?;
    let (member, value) = model.decode(&bytes)?;
    assert_eq!(ticket.property(&member)?.declaration.kind, "Person");
    assert_eq!(value.kind(), "Employee");
    let fields = model.fields(&value)?;
    let name = fields[&MemberId::new("Person", "name")].native::<String>()?;
    let id = fields[&MemberId::new("Employee", "employee_id")].native::<i64>()?;
    assert_eq!((name.as_str(), *id), ("Ada", 42));
    println!("Person property holds Employee {name} with ID {id} after decoding.");
    Ok(())
}

fn main() -> Result<(), Error> {
    let mut model = Model::new();
    register_types(&mut model)?;
    let priority = MemberId::new("issue", "priority");
    let action = Action {
        name: "edit".into(),
        target: "priority".into(),
    };
    declare_ticket(&mut model, &action, &priority)?;
    inspect_ticket(&mut model, &action, &priority)?;
    inspect_values(&mut model)
}
