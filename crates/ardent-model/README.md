# ardent-model

Use `ardent-model` to find the effective value of a property and trace where it came from. Each entity can inherit from
a base and an ordered list of tags. These are its prototypes. When you resolve an entity, the model tells you who
declared each property, which prototype led to it and who supplied its value.

The crate resolves typed values, named children, action grants and requirements in memory. It has no Ardent
dependencies. [Ardent core](../ardent-core/src/tags.rs) uses the same prototype walk and contribution rules with its own
declarations. Ardent supplies source facts, runs formulas and providers, checks permissions and stores edits.

[Resolution](docs/resolution.md) · [Value types](docs/value-types.md) · [Ardent adapters](docs/ardent-adapters.md) ·
[API reference](docs/reference.md)

## Run the ticket example

From the workspace root, run the [ticket example](examples/ticket.rs). It needs no Ardent project or running plugins.

```sh
cargo run --locked -p ardent-model --example ticket
```

The first line of the example's output reports two properties with the same local name.

```text
issue.priority = 5 from review, first reached via urgent. review.priority = 2
```

Follow `declare_ticket` and `inspect_ticket` in the example. The ticket lists `urgent` before `review`. Both tags
inherit `issue` and set its priority. The tag `review` also declares a separate priority of its own.

| Qualified member | Declaring owner | First direct route | Value source | Value |
| --- | --- | --- | --- | --- |
| `issue.priority` | `issue` | `urgent` | `review` | 5 |
| `review.priority` | `review` | `review` | `review` | 2 |

The Ardent Inspector groups the first property under `#urgent`. An edit still targets
`MemberId::new("issue", "priority")`. The rest of the example checks these results.

- The child `note` inherits priority 5 until a local zero overrides it.
- The ticket disables the `edit` action and keeps both grantors.
- A supplied formula result is 10 while its replacement input stays 5. The [evaluator example](../ardent-eval/README.md)
  runs the formula on the same inputs.
- The budget is a native `Money` worth 25 USD.
- An assignee declared as `Person` retains the concrete type `Employee` and ID 42 after decoding.

## Try a different tag order

Which columns would change if `review` came first? Try this smaller case in a scratch example at
`crates/ardent-model/examples/priority.rs`. It isolates the one property both tags set.

```rust
use ardent_model::{Entity, Error, MemberId, Model, Property, Value};

fn main() -> Result<(), Error> {
    let mut model = Model::new();
    let key = MemberId::new("issue", "priority");
    let issue = Entity {
        properties: [("priority".into(), Property::new("Integer"))].into(),
        ..Entity::default()
    };
    model.declare("issue", issue)?;

    for (tag, priority) in [("urgent", 3_i64), ("review", 5)] {
        let prototype = Entity {
            base: Some("issue".into()),
            ..Entity::default()
        };
        model.declare(tag, prototype)?;
        model.assign(tag, &key, Value::new("Integer", priority))?;
    }

    let ticket = Entity {
        tags: vec!["review".into(), "urgent".into()],
        ..Entity::default()
    };
    model.declare("ticket", ticket)?;
    let instance = model.resolve("ticket")?;
    let property = instance.property(&key)?;
    if let Some(value) = instance.value(&key)? {
        let priority = value.native::<i64>()?;
        println!("{key} via {} = {priority}", property.route.via);
        println!("Sources: {:?}", property.sources);
    }
    Ok(())
}
```

Run `cargo run --locked -p ardent-model --example priority`. You should see the following output.

```text
issue.priority via review = 3
Sources: [Entity("urgent")]
```

The first visit to `issue` fixes its route. The last tag to set `issue.priority` wins under the default replacement
rule. Reverse the two names in `ticket.tags` to recover the original result. Remove the scratch example when finished.

## Choose where to make a change

| Change | Start here | Relevant tests or source |
| --- | --- | --- |
| Visit order, inherited values or child defaults | [How resolution works](docs/resolution.md) | [Resolution tests](tests/resolution.rs) |
| A native Rust type, record, list or subtype | [Add a value type](docs/value-types.md) | [Value tests](tests/values.rs) |
| Project types, plugin values, Inspector grouping or grants | [Extend an Ardent adapter](docs/ardent-adapters.md) | [Adapter tests](../ardent-core/src/tags/values.rs) and [tag tests](../ardent-core/src/tags/tests.rs) |
| A public operation or an error | [API reference](docs/reference.md) | [Crate exports](src/lib.rs) and [errors](src/error.rs) |

For the project vocabulary, see the [Ardent Object Model](../../AOM.md). After a code change, run `just check-fast` from
the workspace root. It includes the model tests and the ticket example.
