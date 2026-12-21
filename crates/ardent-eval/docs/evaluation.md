# How evaluation works

[Crate README](../README.md) · [Supply inputs](inputs.md) · [API reference](reference.md)

A ticket shows priority 10 in the Inspector. Its stored entry has no priority, and the tag that sets the value says 5.
All three observations agree. The entry leaves the choice to the prototypes, the last contribution supplies 5, and the
formula doubles that input.

## One property has two stages

The [ticket example](../examples/evaluate_ticket.rs) reads the same slot before and after `Rules::resolve`. A slot is a
pair of indices into one revision, `(node, row)`. The declaration key `issue.priority` gives the property its meaning.
The slot identifies the particular occurrence.

| Question about the first ticket | After `bind` | After `resolve` |
| --- | --- | --- |
| Who declared the property? | `issue` | `issue` |
| Which direct tag first led to it? | `urgent` | `urgent` |
| What did the ticket store locally? | Nothing | Nothing |
| What does the slot contain? | Integer 5 | Integer 10 |
| Which source does `origin` report? | The tag `review` | The formula |

`ResolvedFile::bind` asks [Ardent core](../../ardent-core/src/tags/resolution.rs) to combine the supplied facts. For
this integer, the last tag to set the property wins. The [prototype walk](../../ardent-model/docs/resolution.md)
explains why the first route can differ from the last supplier.

`Rules::resolve` evaluates the custom formula and records the result on the bound property. Its local contribution stays
intact. If you need the original replacement input or its source for a trace, read it before evaluation. To inspect the
stored override afterward, read `contribution()`.

## What the formula can read

A formula is an expression in Common Expression Language (CEL). The property being calculated is `this`. The node or tag
that receives the property is the *receiver*.

| Expression | Meaning | On the first ticket |
| --- | --- | --- |
| `this.value` | The receiver's own value | `null` |
| `replace(this)` | The replacement input, including inheritance | `5` |
| `replace(this) * 2` | The ticket's custom formula | `10` |
| `node.properties["issue.priority"]` | The effective value read by a different formula on this node | `10` |

For a list, `union(this)` combines the supplied lists and keeps the first occurrence of each distinct item. A local
clear masks replacement and contributes no items to a union. The
[property input code](../../ardent-core/src/tags/formula.rs) keeps the local, replacement and union inputs separate.

Reading `node.properties["issue.priority"]` inside the formula for `issue.priority` would ask for the result still being
calculated. Use `replace(this)` to transform an inherited value, or `this.value` to use only local input.

## Why row order does not decide the result

Suppose `review.next` reads `node.properties.score + 1` and `review.score` doubles its local value of 4. Both row orders
must give 8 for `score` and 9 for `next`. The evaluator uses the declared scope to resolve short names. A qualified name
avoids a collision when two owners declare `score`.

The [evaluation plan](../src/inherited.rs) visits descendants before their parents. On one node it uses known
dependencies to choose which formulas to try first. A formula that reads a pending result can wait for that result. A
conditional can skip a read entirely. If the remaining formulas wait on each other, the evaluator records a cycle for
the affected properties. Independent calculations can still finish.

A required declaration has a separate constraint. Its dependencies must also be required, even in a branch the current
receiver skips. See [Check a draft or an edit](validation.md) for the distinction between validating a declaration and
deciding which input to request.

## A tag and a node can produce different answers

`Rules::resolve_tags` evaluates the catalog for tag receivers. Read a tag's property with
`definitions.resolve_tag_property(&results, "review", "issue.priority")`. This also handles a declaration with no
calculated entry in the results.

A node has its own local values, source facts and children. A formula that reads a node fact can fail with
`MissingNodeInput` on a tag and succeed on a node. A tag can also leave a writable input for its instances. Evaluate the
actual node to decide whether it satisfies the requirement.

## What survives a revision

Reuse `Rules` for files that share a provider environment. It retains compiled programs. A new file needs its own
outline, assignments, property bindings and receiver inputs. Resolving a file or a tag catalog consumes the draft inputs
for that call. Rebuild them when an answer changes.

A compiled program can remain valid while the answer changes. For example, a reference may point to a node in another
file that just lost a required tag. The host supplies the current reference targets. When `file.checked_references` is
true, the CLI skips reuse of that file's diagnostics based on local inputs alone. The
[sync cache](../../ardent-cli/src/sync/views/context.rs) and
[warning collection](../../ardent-cli/src/sync/views/requirements.rs) belong to the host. The evaluator returns facts
for the revision it received.
