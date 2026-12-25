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

Resolve a short name in the scope of the tag that supplied the expression. Bind `self` to the current node’s view entry
when the formula or rule runs. A qualified key keeps its declared type. The computed component checks the destination
type, including the item type of a list. A property can also return `null`. A template's `when` and every rule must
return a Boolean. Only preconditions can read `arguments`, `today` and `now`.

Inline formulas and rules read typed scalars. Older expressions in a tag's `computed` map receive the display text of
numeric and Boolean properties. For example, the checkbox counter compares its input with `'true'`. The declaration
parser still checks the returned text against the destination type. A legacy String calculation can return a number or a
Boolean. Ardent displays its text.

A read such as `node.properties[node.name]` can select a different property on each node. Ardent checks the result
against the destination type at execution. If a conditional selects a String for an Integer result, that receiver
reports a type error. An empty collection can skip a predicate entirely. When the collection gains an item the predicate
runs and can fail.

`type(node)` is `ardent.Node`. Pass a node to `listPosition`, `sourceRange` and format functions. For example,
`sourceRange([node].only())` reads the node's range. Passing `node['properties']` fails even if the map contains a
`source_range` field. Likewise, `replace` and `union` require the current property's contribution, `this`.

A format function can use the private node index. Counting `children` or `descendants` loads no node fields. Reading
`children[0].name` loads just that field. If CEL reaches the same node through `descendants`, it reuses the name for the
rest of that evaluation.

To iterate over property names or count the supplied properties, use `node.properties` or `node.properties.size()`. In a
rule, iteration, size and map equality check every stored value in the map. Use `"deadline" in node.properties` to check
whether a stored key exists even if the date is invalid.

For a local property named `note`, use `node.properties["self.note"]`. If the short name resolves to that property,
`node.properties.note` reads the same value. Both keys count toward the map size. The view entry ID adds no third key.

Number inputs keep their integer or floating-point representation. Comparisons preserve the exact integer even when the
other operand is a double. For example, an integer count of 9007199254740993 exceeds a limit of 9007199254740992.0. With
an integer input of 5, division by `2` gives 2 and division by `2.0` gives 2.5. Mixed arithmetic fails if conversion to
floating point would lose integer precision. The remainder operator `%` requires two integers. Convert a floating-point
result with `int()` first if you intend to discard the fractional part.

Integer and Number results accept unsigned integers, including list items. You can compare an Integer with an unsigned
limit using either `node.properties.count >= 9223372036854775808u` or
`node.properties['count'] >= 9223372036854775808u`. When a formula combines a signed integer and an unsigned integer,
Ardent computes the exact integer result before choosing how to store it. It uses a signed 64-bit integer if the result
fits and an unsigned 64-bit integer for larger positive values. A result outside both ranges fails with an overflow
error. For example, if `score` is 9223372036854775807, `node.properties.score + 1u` gives 9223372036854775808. Dividing
that result by `-2` gives -4611686018427387904.

Unary minus accepts unsigned integers. For example, `-1u` gives -1 and `-9223372036854775808u` gives the smallest signed
64-bit integer. Negating a larger unsigned value reports overflow when CEL evaluates it.

To return a Range, use a map with exactly two signed integer fields, such as `{'start': -2, 'end': -1}`. The end must be
at least the start. Ardent checks the endpoints on the returned value. You can read fields of records such as `node` and
`sourceRange(node)`. Formulas cannot construct records with `Node{...}` or `Range{...}`.

Reading `node.properties["issue.priority"]` inside the formula for `issue.priority` would ask for the result still being
calculated. Use `replace(this)` to transform an inherited value, or `this.value` to use only local input.

## Why row order does not decide the result

Suppose `review.next` reads `node.properties.score + 1` and `review.score` doubles its local value of 4. Both row orders
must give 8 for `score` and 9 for `next`. The evaluator uses the declared scope to resolve short names. A qualified name
avoids a collision when two owners declare `score`.

The [evaluation plan](../src/inherited.rs) visits descendants before their parents. On each node it tries formulas in
declaration order. CEL resolves variables as it runs and asks the host for the selected entries. A comparison such as
`this == {}` reads the whole contribution. When CEL requests a pending result, `PendingProperty` identifies the property
to wait for. A failure with the same message stays a failure. A conditional can skip a read entirely. If the remaining
formulas wait on each other, the evaluator records a cycle for the affected properties. Independent calculations can
still finish.

A stored view error travels with its key in `node.views`. Accessing that key, testing membership or reading the whole
map exposes the error. A branch that skips the lookup leaves the calculation independent of that view. If the tag view
fails, Ardent cannot determine the node's property bindings. Reading its property map reports the failure. A formula
that only reads `node.name` can still succeed.

A required property needs a nonempty effective value. Its formula can read optional inputs and skip branches. See
[Check action preconditions and report errors](validation.md) for how to display a missing contribution.

## A tag and a node can produce different answers

In a rule, `entity` has the receiver's native type. Use `type(entity) == ardent.Tag` before reading the tag's
`qualified_name`. On an `ardent.Node`, `entity` and `node` name the same receiver. Both kinds expose their effective
values through `entity.properties`.

`Rules::resolve_tags` evaluates the catalog for tag receivers. Read a tag's property with
`definitions.resolve_tag_property(&results, "review", "issue.priority")`. This also handles a declaration with no
calculated entry in the results.

A node has its own local values, source facts and children. A formula that reads a node fact can fail with
`MissingNodeInput` on a tag and succeed on a node. A tag can also leave a writable input for its instances. Evaluate the
actual node to decide whether it satisfies the requirement.

## What survives a revision

Reuse `Rules` for files that share a provider environment. It retains compiled programs and their errors by expression
and declaration scope. Nodes that share an invariant reuse its program even when their local declarations differ. Each
evaluation replaces the previous node's bindings. Changing the required result type or an action argument type requires
a fresh check. The evaluator compiles node-local formulas when it reaches their node and releases them after resolving
that node. The tag catalog reuses matching programs from the open document. It compiles other formulas one at a time and
releases each after processing its last receiver. A new file needs its own outline, assignments, property bindings and
receiver inputs. Rebuild them when the source or its contributions change.

A compiled program can remain valid while the answer changes. For example, a reference may point to a node in another
file that just lost a required tag. The host supplies the current reference targets. When `file.checked_references` is
true, the CLI skips reuse of that file's diagnostics based on local inputs alone. The
[sync cache](../../ardent-cli/src/sync/views/context.rs) and
[warning collection](../../ardent-cli/src/sync/views/requirements.rs) belong to the host. The evaluator returns facts
for the revision it received.
