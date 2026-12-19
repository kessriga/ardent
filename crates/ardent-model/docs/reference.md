# ardent-model API reference

[Crate README](../README.md) · [Public exports](../src/lib.rs) · [Resolution rules](resolution.md)

Import public items from `ardent_model`. The tables show the successful result of each fallible operation. Except for
`new` and `default`, the `Model` methods below return `Result<_, Error>`.

## Build a catalog

[Catalog](../src/catalog.rs) · [Declarations](../src/entity.rs) · [Qualified names](../src/graph.rs)

| Operation | Result or effect |
| --- | --- |
| `Model::new()` | Catalog with `String` (`String`), `Integer` (`i64`), `Number` (finite `f64`) and `Boolean` (`bool`). |
| `Model::default()` | Empty catalog. |
| `declare(name, entity)` | Insert an `Entity` with an optional base, ordered tags and local declarations. |
| `register(name, entity, implementation)` | Declare an entity and bind a `ValueType` implementation to the same name. |
| `MemberId::new(owner, name)` | Qualified key for a property or field. |
| `Property::new(kind)` | Property with `Inheritance::Replace`, no explicit default and no extra constraint. |
| `Field::required(kind)`, `Field::optional(kind)` | Field declaration. Both fields and properties accept a `Constraint` function in `check`. |

The catalog accepts forward references. Resolution checks nested declarations even for empty lists and absent optional
fields. Recursive field types are legal. A cycle through bases or tags fails the prototype walk.

Assignment, default lookup, encoding and decoding all check the declaring owner's prototype graph, the property's
declared type, its property prototype and any explicit default. A broken declaration can fail any of these operations
even when the supplied value is valid.

## Inspect a receiver

[Resolution](../src/resolve.rs) · [Membership](../src/membership.rs) · [Resolution tests](../tests/resolution.rs)

| Operation | Successful result |
| --- | --- |
| `model.resolve(receiver)` | `ResolvedInstance` borrowing the catalog and receiver name. |
| `model.resolve_child(receiver, child)` | Instance with the given `Child` defaults applied before local values. |
| `instance.property(key)` | Borrowed `ResolvedProperty`, even if its effective value failed. |
| `instance.value(key)` | `Some(&Value)` for a present value or `None` for absence. A failed result returns `Err`. |
| `property.union()` | Combined list input or `None`. Requires a list declaration. |
| `instance.supply(key, origin, result)` | Update this snapshot with a `Calculation::Formula` or `Calculation::Provider` result. Read `value` to check the outcome. |
| `model.default_for(key)` | Optional validated default. Leaves stored and effective values unchanged. |

On `ResolvedProperty`, `declaration` describes the property and `prototype` comes from the declared type. `route`
identifies the owner and first direct prototype. `local` holds the receiver's optional `Contribution`. `replacement`
holds the last input value, if present. `effective` holds the result and `sources` lists its origins as
`Source::Entity`, `Source::ChildDefault` or `Source::Calculated`.

Other `ResolvedInstance` fields expose `children` by name, `actions` by `Action` (name and target), `requirements` by
qualified member, and `rules` as pairs of `Visit` and `Rule`.

## Work with values

[Value and ValueType](../src/value.rs) · [Record and List](../src/composite.rs) · [Value tests](../tests/values.rs)

| Operation | Result or effect |
| --- | --- |
| `Value::new(kind, data)` | Construct a value with an owned payload. This constructor performs no validation. |
| `value.kind()`, `value.native::<T>()` | Read the concrete type name or borrow the exact Rust payload. The borrow can fail. |
| `model.parse(kind, text)`, `model.format(value)` | Parse and validate a value, or validate and format it as text. |
| `model.is_assignable(expected, actual)` | Check the registered type relationship. An unrelated type yields `false`. |
| `model.validate(expected, value)` | Check the actual payload, ancestor constraints, list items and fields against the expected type. |
| `model.field_declarations(kind)` | Map from qualified keys to field declarations, including inherited fields. |
| `model.fields(value)` | Extract the fields exposed by the implementation as `Fields`. |
| `model.equal(a, b)` | Validate both operands and compare their concrete types and payloads. |
| `model.encode(key, value)`, `model.decode(bytes)` | Exchange `Vec<u8>` and `(MemberId, Value)` between compatible catalogs. |

`ValueType` requires `Repr`, `parse`, `format` and `equal`. Override `validate` for payload constraints,
`validate_subtype` for descendant values and `intrinsic_default` for a type's default. The
[value type guide](value-types.md) covers field editing, typed equality and the 31-level nesting limit.
[Encoding](../src/encoding.rs) preserves concrete record and list item types.

## Change a property

All [edit methods](../src/edit.rs) take `&mut Model` and return `Result<(), Error>`.

| Method | Effect on the receiver |
| --- | --- |
| `assign(receiver, key, value)` | Check the declaration and property constraints, then store `Contribution::Set(value)`. |
| `clear(receiver, key)` | Store `Contribution::Clear`. This masks replacement values and contributes no items to union. |
| `restore(receiver, key)` | Remove the local contribution. |
| `edit_field(receiver, key, field, change)` | Copy the effective composite and assign the edited value. `None` removes an optional field. |
| `edit_child_field(parent, name, receiver, key, field, change)` | Resolve the named child's scoped defaults before copying the composite. |

## Reuse an operation in an adapter

[Walk](../src/graph.rs) · [Inputs](../src/inputs.rs) · [Membership](../src/membership.rs) ·
[Ardent callers](ardent-adapters.md)

| Operation | Contract |
| --- | --- |
| `walk(roots, parents)` | Return ordered `Visit { owner, via }` entries. The callback returns `Ok(Some(parents))` for an active entity, `Ok(None)` to skip it, or `Err` for a lookup failure. |
| `Visit::record` | Append the visit unless the last entry already has that owner. |
| `default_value(kind, explicit)` | Prefer the explicit default, then the intrinsic default. The caller validates the candidate. |
| `union(lists, distinct)` | Keep items accepted by the caller's distinctness check, in order. An empty input iterator yields `Ok(None)`. |
| `Child::contribute` | Record the contributor and replace defaults by qualified key. |
| `Choice::grant` | Record grantors and retain the first specified local restriction. |
| `RuleScope::includes` | Match invariants or preconditions for the supplied set of action identities. |

## Diagnose an error

[`Error` variants](../src/error.rs) · [`WalkError` variants](../src/graph.rs)

| Error | Check first |
| --- | --- |
| `Duplicate`, `Unknown`, `Cycle` | Entity names, missing prototypes and cycles across bases and tags. |
| `UnknownType`, `Incompatible` | Type registration and the path from the concrete type to the declared type. |
| `Representation` | The Rust payload type and whether the adapter can preserve it. |
| `Undeclared`, `Required` | Qualified owner, contributor scope and missing required fields. |
| `Member { member, source }` | Follow `source` for the cause. Nested wrappers identify the property and field. |
| `Invalid`, `NestingLimit`, `Encoding` | Validation details, value depth or the encoded input. |
| `WalkError::Cycle`, `WalkError::Lookup` | Inspect the cyclic owner or the parent callback's original error. |
