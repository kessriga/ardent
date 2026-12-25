# ardent-eval

Use `ardent-eval` to calculate the effective properties of a node or tag and check the rules that apply to it. Supply
the declarations, an outline and the facts for one revision. You can then ask what a formula returned, where the value
came from and which required properties have no value.

[How evaluation works](docs/evaluation.md) · [Supply inputs](docs/inputs.md) ·
[Check action preconditions and report errors](docs/validation.md) · [API reference](docs/reference.md)

## Evaluate a ticket

The [`ardent-model` ticket](../ardent-model/README.md) supplies a formula result of 10 for a priority of 5. The
[evaluator example](examples/evaluate_ticket.rs) runs the formula that produces that result. It builds a one-node
outline in memory. You only need the Rust workspace. The example uses its own declarations and the built-in formula
engine.

From the workspace root, run the example.

```sh
cargo run --locked -p ardent-eval --example evaluate_ticket
```

Each line shows the first route to the declaration, the input to the formula and the effective result.

```text
issue.priority via urgent | 5 from review | result 10
issue.priority via review | 3 from urgent | result 6
issue.priority via urgent | 4 from ticket | result 8
```

Follow the first ticket through the example.

1. `issue` declares an integer property named `priority`. Its formula is `replace(this) * 2`.
2. The ticket lists `urgent` before `review`. Both inherit `issue`. The first route to the declaration goes through
   `urgent`, which sets priority to 3. Then `review` sets it to 5.
3. `file.bind` assigns `issue.priority` to slot `(0, 0)`, the first property row on the first node. At this point
   `file.origin` identifies `review` as the source of 5.
4. `rules.resolve` runs the formula. The result is 10. Its source is now `Calculation::Formula`. `file.check_required`
   checks that the result satisfies the requirement.

The second ticket reverses the tags. The third uses the original order and sets a local priority of 4. The example
checks that the local contribution stays 4 after the formula returns 8. Saving 8 as the input would double it again on
the next evaluation.

## Try a local zero

Add this case to the array in `main` and run the same command again.

```rust
(["urgent", "review"], Some(0), "ticket", 0),
```

The last line should read `issue.priority via urgent | 0 from ticket | result 0`. Zero overrides the inherited 5 and
satisfies the requirement. Remove the extra case when you finish.

## Choose where to start

| Goal | Guide | Implementation |
| --- | --- | --- |
| Explain a value or trace a formula dependency | [How evaluation works](docs/evaluation.md) | [Property bindings](src/file.rs) and [evaluation](src/inherited.rs) |
| Connect a scanner, a view plugin or a tag catalog | [Supply inputs](docs/inputs.md) | [Source and stored inputs](src/source_inputs.rs) |
| Check action availability and inspect failures | [Check action preconditions and report errors](docs/validation.md) | [Requirements](src/requirements.rs) and [predicates](src/predicates.rs) |
| Find a type, method or error | [API reference](docs/reference.md) | [Crate exports](src/lib.rs) |

For the vocabulary, see the [Ardent Object Model](../../AOM.md). For an example that reads project files, follow
[the CLI's document assembly](../ardent-cli/src/browse.rs).
