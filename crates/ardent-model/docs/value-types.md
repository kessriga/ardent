# Add a value type

[Crate README](../README.md) · [API reference](reference.md)

Start by deciding whether Rust code or runtime declarations define the shape of the value. The
[ticket example](../examples/ticket.rs) uses a Rust struct for `Money` and a runtime record for `Employee`. Both
participate in the same prototype graph.

| Data | Register with `Model::register` | Rust payload |
| --- | --- | --- |
| A Rust type with its own parser or invariants | Your implementation of `ValueType` | Your `Repr`, such as `Money` |
| Fields declared at runtime | `Record` | `Fields`, a map from `MemberId` to `Value` |
| A list of typed items | `List { item: "Person".into() }` | `Vec<Value>` |
| An existing Ardent type such as `system.Range` | [Use the adapter](ardent-adapters.md#register-an-ardent-type) | `FieldValue` for the range |

Use `Model::new()` to start with the built-in scalar types. `Model::register` declares the type entity and binds its
implementation in one call. Calling `declare` first for the same name causes `Error::Duplicate`. Forward references are
allowed. Finish registering the types and declaring the prototypes before reading or assigning values.

## Implement a native type

Follow `Money`, `CurrencyAmount` and `register_types` in [ticket.rs](../examples/ticket.rs). `Money` holds the amount
and currency. `CurrencyAmount` implements the [trait](../src/value.rs) for that payload.

1. Set `type Repr = Money`. The payload must satisfy `Send + Sync + 'static`. Return owned data from `parse` and borrow
   it in `format` and `equal`. For the example, `25 USD` must format and parse back to the same amount and currency.
2. Put invariants in `validate`. The example accepts three uppercase ASCII letters for the currency. It rejects `25 US`
   even though the parser can split the amount and the currency. This check also applies when a caller constructs a
   `Value` directly and assigns it.
3. To expose fields, declare them on the type entity and return the same qualified keys from `fields`. The example
   exposes `Money.amount` as `Integer` and `Money.currency` as `String`. Use `value.native::<Money>()?` for the exact
   Rust representation or `model.fields(value)?` to inspect the fields by name.
4. For an editable type, implement `replace_fields`. The example leaves `Money` read-only at the field level.
   [Ardent's range adapter](ardent-adapters.md#register-an-ardent-type) shows how to rebuild an editable value.
5. Test the round trip through `Model::format` and `Model::parse`. Compare the values with `Model::equal` and check any
   representation details that matter to a property constraint.

If a subtype uses a different Rust representation, implement `validate_subtype` **on the ancestor**. Its default
implementation borrows the ancestor's `Repr` and calls `validate`. A custom implementation can use
`model.fields(value)?` to check the shared fields instead. The catalog still checks all inherited field declarations.

## Accept an employee in a person property

Use `Record` when the catalog supplies the fields. This smaller version of the ticket keeps the two fields needed to
demonstrate assignment and decoding. Save it as `crates/ardent-model/examples/employee.rs` and run
`cargo run --locked -p ardent-model --example employee` from the workspace root.

```rust
use ardent_model::{Entity, Error, Field, Fields, MemberId, Model, Property, Record, Value};

fn main() -> Result<(), Error> {
    let mut model = Model::new();
    let person = Entity {
        fields: [("name".into(), Field::required("String"))].into(),
        ..Entity::default()
    };
    let employee = Entity {
        base: Some("Person".into()),
        fields: [("employee_id".into(), Field::required("Integer"))].into(),
        ..Entity::default()
    };
    model.register("Person", person, Record)?;
    model.register("Employee", employee, Record)?;

    let issue = Entity {
        properties: [("assignee".into(), Property::new("Person"))].into(),
        ..Entity::default()
    };
    model.declare("issue", issue)?;
    let key = MemberId::new("issue", "assignee");
    let name = model.parse("String", "Ada")?;
    let id = model.parse("Integer", "42")?;
    let fields = Fields::from([
        (MemberId::new("Person", "name"), name),
        (MemberId::new("Employee", "employee_id"), id),
    ]);
    model.assign("issue", &key, Value::new("Employee", fields))?;

    let issue = model.resolve("issue")?;
    let Some(value) = issue.value(&key)? else {
        return Err(Error::Invalid("assignee is absent".into()));
    };
    let (member, decoded) = model.decode(&model.encode(&key, value)?)?;
    assert_eq!(issue.property(&member)?.declaration.kind, "Person");
    assert_eq!(decoded.kind(), "Employee");
    assert!(model.equal(value, &decoded)?);
    Ok(())
}
```

The program exits silently when the assertions pass. Remove the `employee_id` entry from `fields` and the `let id` line,
then try again. Assignment fails because the concrete type requires that field, even though the property declares
`Person`. Remove the scratch example when finished.

The relationship is **nominal**. `Employee` reaches the registered type `Person` through its base. Ordered tags can also
introduce supertypes, as `Contactable` and `Taxpayer` do in the full example. An ordinary tag can connect two types, but
only a registered type can receive a value. Two unrelated records with identical fields remain incompatible. The
declared type selects the property's prototype through `Entity::property_base`.

## Edit a field without losing its type

Use `model.edit_field(receiver, &key, &field, Some(value))` to replace a field or pass `None` to remove an optional
field. Use `edit_child_field` when the displayed value includes a
[named child default](resolution.md#two-kinds-of-default).

The model copies the current composite, checks the field, calls `replace_fields` and validates the rebuilt value. If the
edit supplied a `Name` that inherits `String`, the rebuilt field must still be a `Name`. A failed edit leaves the old
value intact. A successful edit stores the **whole composite** locally. Later edits to an ancestor will appear only
after the receiver restores the property.

## Equality and list union

`Model::equal` validates both operands. Valid values of different concrete types compare unequal. Implement `equal` for
two valid payloads of the same type. Check that union keeps the first occurrence when two values compare equal.

- Implement `equality_key` only if every valid value has a stable key. For one concrete type, two keys must match
  exactly when `equal` returns true. Without a key, union compares items directly.
- A list can opt into `uses_ordered_item_equality` when equality compares length and each typed item in order. Keep the
  default for unordered collections. Records use qualified fields for comparison. A missing key inside a record or
  ordered list causes union to compare the containing values directly.
- A list subtype must keep or narrow the item type required by every inherited list. Check intermediate types too.
  Narrowing the final type cannot repair a parent that widened its item type.

## Check interchange between catalogs

`encode` records the qualified property, declared type and concrete value. Before calling `decode` in a second catalog,
declare the same property and all referenced prototypes. Register every nested type and its supertypes. Decoding checks
the declarations and validates the recovered value against the receiving property.

The [encoder](../src/encoding.rs) handles `Record` fields and declared list items recursively. Other native types use
their formatter and parser, even if they privately store `Fields` or `Vec<Value>`. Implementing `item_type` opts into
list encoding and requires a `Vec<Value>` payload. The outer value counts as level one of the 31-level nesting limit.
Each nested field or list item adds one level.

Add regression cases to [the value tests](../tests/values.rs) for an invalid input, the closest valid case and a round
trip. If you change equality, also check [union behavior](../tests/resolution.rs).
