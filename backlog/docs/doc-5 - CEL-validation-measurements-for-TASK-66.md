---
id: doc-5
title: CEL validation measurements for TASK-66
type: other
created_date: '2026-12-19 11:31'
updated_date: '2026-12-19 12:00'
---
## Recommendation

Use upstream `cel-core` to check Common Expression Language (CEL) types inside the computed guest. Keep `cel` for
execution and the guest's existing analysis of reads.
[Decision 13](../decisions/decision-13%20-%20Check-CEL-types-and-dependencies-in-the-computed-guest.md) sets out the
proposed split. TASK-68 must verify compatibility with real project declarations before switching.

## Results on 19 December 2026

All five variants accepted the 28 valid declarations. The shipped checks missed four of the 26 invalid declarations.
Moving Core's inference into the guest caught the bad regular expression call. Only the two external checkers also
caught all three nested collection errors. The [fork](https://github.com/nodeve-com/cel-core) gave the same verdicts as
[upstream](https://github.com/ponix-dev/cel-core), so this corpus gives no reason to depend on the fork.

| Guest | Invalid rejected | Invalid missed | Component bytes | Compile (µs) | Evaluate (µs) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Shipped | 22 | 4 | 4,304,109 | 2,215 | 70.6 |
| Rebuilt control | 22 | 4 | 4,260,706 | 2,288 | 75.3 |
| Consolidated | 23 | 3 | 4,285,348 | 2,522 | 81.9 |
| cel-core 0.5.1 | 26 | 0 | 4,628,665 | 2,774 | 79.6 |
| cel-core-nodeve 0.5.2 | 26 | 0 | 4,628,633 | 3,138 | 103.3 |

The upstream adapter added 367,959 bytes (8.6%) and about 0.49 ms per compilation over the control. Inferred reads,
returned values and which evaluations failed agreed across all five variants. Four valid declarations failed on the
empty sample. They needed a missing property, a nonzero divisor, a deadline or a matching child. All 28 evaluated
without error on the populated sample. A Boolean false still denies the action.

Each variant used the same host policy. The counts include errors caught by the host. They measure the combined
validation path. The CLI declaration verdicts matched the verdicts after adding the direct guest probes in this corpus.

## Cases that separate checking from execution

The [rule tests](../../crates/ardent-cli/src/browse/computed_tests/predicates.rs) already cover `[node.name][0]` and
`children.all(c, c.name.size())`. The current CLI rejects both. Adding a level of nesting changes the result.
`[[node.name]][0][0]` and `{'ok': {'v': node.name}}.ok.v` each produce a string. The current declarations pass, then the
evaluator rejects the result as a Boolean. The nested predicate `children.all(c, [[c.name]][0][0])` returns true on an
empty collection and fails on one child.

Core and the guest pin `cel` 0.16.1. [Core](../../crates/ardent-core/Cargo.toml) disables the defaults. The
[guest](../../guests/computed/Cargo.toml) enables regex, chrono and ext_encoders. In Core, an unrecognized overload can
fall back to a dynamic type. In the guest, the current call check verifies the function name and argument count.
`children.all(c, c.name.matches(2))` passes both checks and returns true for empty children. With one child it fails
because `matches` needs a string pattern.

For a property rename, compare these two preconditions.

```cel
arguments.property != 'task.count' || arguments.value >= 0
arguments.property != 'task.' + 'count' || arguments.value >= 0
```

Both see the arguments `property` and `value`. Both reject −1 and accept 2 for `task.count`. The
[rename check](../../crates/ardent-cli/src/browse/computed/predicates.rs) blocks the first and permits the second. After
a rename the old comparison can pass for every value of the renamed property. This test calls the rename check directly.
It does not write project data.

## What the guest read

| Case | Inferred inputs | Empty sample | Populated sample |
| --- | --- | --- | --- |
| Optional guard | Receiver frequency and count | true | true |
| Missing input | Receiver frequency | Missing key | true |
| Dynamic lookup | Receiver name and all receiver properties | false | true |
| Nested comprehension | Count on children and descendants | true | true |
| Keyed label | Receiver key-name, child name and content | No match | api |
| View filter | Only the markdown-task view | 0 | 1 |
| Local contribution | this | 3 | 8 |
| Date operation | markdown.task.deadline | Missing key | 2028-02-29 |
| Heading level | Node identity | true | true |
| Division | Receiver count | Division by zero | 5 |

The required calculation that reads optional frequency in an unreachable branch fails at declaration time. The host also
rejects a cycle, a dynamic key, an unverified read on a child and a required calculation that is always absent. The same
dynamic lookup is legal in an invariant. A property can return `null` successfully. A rule must return Boolean true. A
constant false rule is legal to declare and still fails when checked.

## What the diagnostics tell the author

The upstream checker reports the expected Boolean and the actual string for the nested list and map. It identifies the
bad `matches(string, int)` call. For the nested predicate it reports an internal `_&&_` overload on a string and a
Boolean. TASK-68 should point to the predicate and explain that it needs a Boolean. Expose the declaring owner, rule or
property and expression location with each diagnostic.

Every variant rejects an unknown argument, string plus integer on the property selector, `startsWith` on an integer list
item, the wrong arity, an unknown function and a call to the action `setProperty`. They also reject passing text to
`markdown.headingLevel` or using its integer result as a rule. Calling `nextDate` on text fails. A typed provider value
for 28 February 2028 produces 29 February. The adapter models the two date operations explicitly. Provider identity and
provider errors still need runtime checks.

## What ran

From the repository root on arm64 macOS 27.2.1 with Python 3.9.6, Rust 1.96.0 and Wasmtime 49.0.7, run

```sh
rustup target add wasm32-wasip2
python3 spikes/task-66/measure.py
```

The [driver](../../spikes/task-66/measure.py) uses Cargo's locked release builds for the WebAssembly components. It
copies the CLI and format host under `target/task-66/workspace` and adds a test there. The test uses Ardent's Wasmtime
linker, store, provider imports, declaration checks and result conversions. It loads the component selected by the
driver. The checkout's source and embedded evaluator stay unchanged. The scratch test binary builds under
`target/task-66/native`. The adapters depend on the source layout at `18fda0c2`.

Each variant reads [the same cases](../../spikes/task-66/cases.json). Each row gives an ID, consumer, expected
declaration validity and expression. The four plugin rows name declarations in
[the shared list tags](../../guests/shared/list-tags.json). The driver reads the formulas there. The test binds the
installed Markdown heading function and the DateTime provider. Other inputs are small JSON fixtures. The empty sample
has no children, no deadline, no frequency and a zero count. The populated sample has one child, a deadline, a frequency
of three and a count of two. Each sample supplies the same clock and a typed `set-property` invocation with different
integer values.

The driver writes one JSON file per variant in `target/task-66/results/`. Each records the expression, inferred reads,
declaration diagnostic, guest call diagnostic, rename result where applicable, both evaluation outcomes, fuel and
timings. A null list of property names in a present fact record means the whole map. An empty list means no property
reads. For comparison the test also runs expressions that static checks rejected when the guest could compile them. A
successful evaluation of such an expression grants no permission. Syntax and effect failures stop guest compilation.

## Where validation happens today

1. [Core](../../crates/ardent-core/src/tags/rules.rs) parses the rule, checks whether it can return a Boolean, compiles
   it with effects forbidden and rejects time or arguments in an invariant.
2. [The CLI](../../crates/ardent-cli/src/browse/computed/predicates.rs) loads signatures and supplies the declaration
   scope to Core's type inference. It checks guest diagnostics, variables and argument names. It evaluates constant
   rules.
3. [The guest](../../guests/computed/src/inputs.rs) tracks reads and checks calls before macro expansion.
   [Its environment](../../guests/computed/src/lib.rs) adds `only`, `listPosition`, `sourceRange`, `replace`, `union`,
   format functions and value operations to the standard library. A format function takes a node and returns a Boolean,
   an integer or text. The experiment calls `markdown.headingLevel` and `nextDate`.
4. [The CLI](../../crates/ardent-cli/src/browse/computed/inherited.rs) binds reads for required formulas to scoped keys.
   [Core](../../crates/ardent-core/src/tags/requirements.rs) follows these dependencies and rejects cycles and inputs
   that the receiver cannot guarantee. Ordinary optional calculations can still fail when evaluated.

## Candidate selection

The comparison holds the interpreter and the guest's read analysis fixed. The system still needs to track reads by
receiver, children and descendants, distinguish named keys from dynamic access and omit the implicit copy in `filter`. A
checked result type alone cannot answer those questions.

- The control rebuilds the current guest. The shipped component measures what a reader runs today.
- The consolidated prototype borrows [Core's inference methods](../../crates/ardent-core/src/tags/rules/types.rs). It
  visits the guest's unexpanded syntax tree with the same function table as execution. It uses a fixed property schema,
  including one List of Integer. It keeps the existing limits of inference by broad type.
- [cel-core 0.5.1](https://docs.rs/cel-core/0.5.1/cel_core/struct.Env.html) and
  [cel-core-nodeve 0.5.2](https://docs.rs/cel-core-nodeve/latest/cel_core/) each parse the expression again. The adapter
  declares node and action fields, property names, collections, built-ins, Markdown signatures and the two date
  operations. The checker sees dates as maps. The running guest verifies the provider's value identity.

A map of dynamic values hid known field types. Using message types alone rejected `arguments['property']`. The
[adapter](../../spikes/task-66/external.rs) therefore declares record fields, indexing, membership and size. It treats
literal string indexes as fields on the checker's tree. Otherwise the checker sees a string index but cannot infer that
`node.properties['task.count']` is an integer. The interpreter still receives the original text. Unknown property types,
computed keys and the generic `set-property` value stay dynamic.

The experimental guests replace Core's second inference pass for rules. The initial configuration checks, required
dependency traversal and CLI scope policy still apply. The prototype prefixes each direct probe with a line giving its
result category. The shipping interface has no parameter for this information. All three adapters use a fixed
environment for the experiment. They do not implement project schema transfer or cache invalidation.

[cel-emit](https://docs.rs/cel-emit/latest/cel_emit/) uses the cel-core checker and generates Rust.
[ferricel-core 0.15.0](https://crates.io/crates/ferricel-core/0.15.0) generates an executable module for each expression
and brings its own Wasmtime runtime. Neither supplies another standalone checker for this guest.
[cel-cxx](https://docs.rs/cel-cxx/latest/cel_cxx/index.html#platform-support) lists Emscripten for WebAssembly.
[cel-go](https://github.com/cel-expr/cel-go) would require a separate language toolchain and a bridge to the component.
The spike compared Rust checkers that could run in the current component build. It did not test those ports or infer
that they cannot work.

## What the measurements cover

Size is the uncompressed component in bytes. Compare changes against the control built with the same toolchain. The
embedded binary differs from that rebuild. The numbers exclude the host binary and other plugins.

Each timing is the median across the common valid declarations of the median of 11 samples per expression. Compilation
includes instantiating the guest and calling `compile_with_functions` on an existing engine. Evaluation reuses a
compiled formula with the populated sample and includes provider calls and result conversion. The host is a Cargo test
build. Timings exclude native declaration checks, building the engine and collecting document inputs. The project's fast
tests ran concurrently. The point estimates describe this run. They cannot predict end-to-end latency or rank close
timings. The driver also reports Cargo build times, which depend on the cache.

The [host](../../crates/ardent-format/src/runtime/computed.rs) limits source to 16 KiB, input to 1 MiB and a call to 40
million fuel units. Compilation has its own allowance. The [CLI](../../crates/ardent-cli/src/browse/computed.rs) shares
240 million units across a document. The probe starts each evaluation with that allowance. The
[store](../../crates/ardent-format/src/runtime.rs) caps each linear memory at 64 MiB. The guest sets a 100,000 iteration
limit.

For every variant the [probe](../../spikes/task-66/probe.rs) checks a source and input each one byte over the limit. It
gives a constant one fuel unit and runs a nested `all` over 500 identical children. Both evaluations must report an
execution limit. Reusing the formulas with enough fuel or an empty list must succeed. The probe does not separately
exhaust memory or isolate the iteration cap from fuel. The fixed schema also leaves the cost of large environments open.
