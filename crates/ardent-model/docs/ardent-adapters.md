# Extend an Ardent adapter

[Crate README](../README.md) · [API reference](reference.md)

`ardent-core` depends on `ardent-model`. Keep a change in the model if you can describe and test it using only entities,
typed values and declarations. Put the translation from project settings, provider metadata or stored values in
[`ardent_core::tags`](../../ardent-core/src/tags.rs).

Ardent already has a catalog in `TagDefinitions`. Its callers can use `walk`, `Child`, `Choice` and the input functions
directly against that catalog. Reserve `Model` for callers that need an independent collection of entities. Building a
new catalog for every node would repeat the same work across an outline.

## Register an Ardent type

There are two APIs named `ValueType`.

| Name | Role | Example |
| --- | --- | --- |
| [`ardent_model::ValueType`](../src/value.rs) | Trait for a Rust representation, its operations and validation | `Adapter` implements it with `Repr = FieldValue`. |
| [`ardent_core::tags::ValueType`](../../ardent-core/src/tags.rs) | Enum selecting an Ardent type, including configured bounds and plugin selectors | `ValueType::Range` maps to the model name `system.Range`. |

Use `TagDefinitions::register_value_type` to bring an Ardent type into an independent model. This example registers a
range and its two integer fields. It accepts user input with leading zeros and checks that the resulting value has
Ardent's canonical spelling.

Run this example in `ardent-core`, which already depends on `ardent-model`. Create the `examples` directory if needed,
save the code as `crates/ardent-core/examples/range.rs` and run `cargo run --locked -p ardent-core --example range` from
the workspace root.

```rust
use ardent_core::tags::{TYPE, TagDefinitions, ValueType};
use ardent_model::{Entity, Error, MemberId, Model};

fn main() -> Result<(), Error> {
    let tags = TagDefinitions::default();
    let mut model = Model::default();
    for name in [TYPE, "system.property"] {
        model.declare(name, Entity::default())?;
    }
    for kind in [ValueType::Integer, ValueType::Range] {
        tags.register_value_type(&mut model, kind)?;
    }

    let range = model.parse("system.Range", "02..05")?;
    assert_eq!(model.format(&range)?, "2..5");
    let fields = model.fields(&range)?;
    let end = MemberId::new("system.Range", "end");
    assert_eq!(model.format(&fields[&end])?, "5");
    Ok(())
}
```

The assertions pass silently. Remove the scratch example when finished.

### Adapt a project type

1. Resolve the project's type metadata. [`type_entity`](../../ardent-core/src/tags/type_entities.rs) maps a selector to
   its model name. A provider type needs its format metadata before registration. The host calls the provider to
   validate project input and supplies canonical text. Registration itself starts no plugin.
2. Check the [registration code](../../ardent-core/src/tags/values.rs). Declare the type root, the selected property
   prototype and any contributing tags in the independent catalog. Register field types and list item types too. The
   example uses empty root declarations because it needs no project extensions.
3. Register `kind.unconfigured()` for a bounded integer or integer list. Keep the configured `kind` on the property and
   validate its bounds there. Registering a configured selector returns `Error::Invalid`.
4. Implement both directions of a conversion at the adapter boundary. For a composite, check `fields` and
   `replace_fields` together. In the example, setting the end to 1 would invalidate the range. Setting it to 8 should
   yield `2..8`. Test both edits and confirm the failed one leaves `2..5` intact.

### Preserve values across a round trip

Use `Model::parse` for user input. Code constructing a raw `FieldValue` must supply a representation the decoder will
recover. Test these cases in [the adapter tests](../../ardent-core/src/tags/values.rs).

| Case | What to preserve |
| --- | --- |
| Range | Raw text must already use `2..5`. Parsing `02..05` performs the normalization. |
| Integer | Use `FieldValue::Integer` for values that fit in `i64`. Reserve `Unsigned` for larger integers. |
| Number | Preserve a floating-point `1.0` even when it compares equal to integer `1`. A property can inspect the representation. |
| List | A plain Ardent array loses concrete item subtypes. `ListAdapter::format` rejects that conversion. Use `Model::encode` for typed interchange in memory. |

Ardent owns the project file format. A change to the model's [in-memory encoding](../src/encoding.rs) should leave
existing project files readable without rewriting them.

## Choose the prototype walk

Start at [`TagDefinitions::prototype_routes`](../../ardent-core/src/tags.rs). It passes a parent lookup to
[`walk`](../src/graph.rs). The model controls visit order and detects cycles. Ardent decides which edges to follow and
how to handle missing declarations.

| Caller | Route selection | Effect |
| --- | --- | --- |
| `property_keys` | `PrototypeEdges::All` | Include optional applications when listing declarations. Skip deferred tags. |
| `property_routes` | `PrototypeEdges::BeforeFormatResolution` | Keep the first known route for each property while some branches are unresolved. |
| `action_declarations` and `requirements` | `PrototypeEdges::Required` | Follow contributing edges only. Fail if a required tag is unavailable. |
| Declaration labels | `visit_known_prototypes` | Inspect known contributors and report whether the walk was complete. |

For example, `#urgent` can inherit `#issue` while both tags appear on the same node. With `#urgent` first,
[`property_routes`](../../ardent-core/src/tags/metadata.rs) records `urgent` for `issue.priority`.
[`DirectGroups`](../../ardent-tui/src/inspector/folds/sections.rs) uses that route for the Inspector heading. Keep the
declaring owner and edit target unchanged. Check both tag orders in the
[Inspector tests](../../ardent-tui/src/inspector/folds/tests.rs).

An optional application can expose a declaration without granting an action or imposing a requirement. A command can
keep its `>` marker while a required plugin is unavailable. Always check the underlying action and its preconditions
before writing. The [tag tests](../../ardent-core/src/tags/tests.rs) cover the difference between displaying a known
declaration and authorizing an action.

## Trace a value through Ardent

| Symptom | Follow these calls | What to check |
| --- | --- | --- |
| A formula reads the wrong input | [CLI input construction](../../ardent-cli/src/browse/computed/inputs.rs) → [`property_inputs`](../../ardent-core/src/tags/formula.rs) | Keep local, replacement and union inputs distinct. A clear masks replacement and contributes no union items. |
| A default bypasses validation | [`property_default`](../../ardent-core/src/tags/defaults.rs) → [`default_value`](../src/inputs.rs) | The model selects a candidate. Ardent checks property settings, references and provider text. |
| A child inherits another child's value | [Child defaults](../../ardent-core/src/tags/child_defaults.rs) → [`Child::contribute`](../src/membership.rs) | Merge by name and qualified key. [Sync](../../ardent-cli/src/sync/views/defaults.rs) matches actual children. |
| An action appears twice or skips a check | [Grants](../../ardent-core/src/tags/metadata.rs), [requirements](../../ardent-core/src/tags/requirements.rs) and [rules](../../ardent-core/src/tags/rules.rs) | Retain all grantors and the receiver's restrictions. Resolve preconditions against the action's own prototypes. |

Put a regression test beside the code that made the decision. For a change spanning both crates, test the model rule
with plain entities and the translation with Ardent declarations. Run `just check-fast` from the workspace root.
