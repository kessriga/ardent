# How resolution works

[Crate README](../README.md) · [API reference](reference.md)

An `Entity` can describe a prototype, an object you want to inspect, or both. The **receiver** is the entity you pass to
`Model::resolve`. Resolution returns a snapshot that borrows the catalog. Finish reading the snapshot before you edit
the model, then resolve again to see the change.

## One declaration can have several paths

In the [ticket example](../examples/ticket.rs), `ticket` has two tags. Both inherit the same base.

```text
ticket
├── urgent  → issue
└── review  → issue
```

The [prototype walk](../src/graph.rs) follows an entity's base first and its tags in order. It visits each ancestor
before its descendants and visits a shared ancestor once. The model adds the receiver last. For this ticket the order is
`issue`, `urgent`, `review`, `ticket`.

| Visit | Effect on `issue.priority` |
| --- | --- |
| `issue` | Declares the property as `Integer`. The first route to it is `urgent`. |
| `urgent` | Supplies 3. |
| `review` | Supplies 5. Its own declaration `review.priority` starts a separate property. |
| `ticket` | Supplies no local priority, so the effective value is 5. |

Three parts of the result answer different questions.

- **Identity.** The key `MemberId::new("issue", "priority")` names the declaration. Keep the owner and name separate.
  Owners can contain dots.
- **Route.** `property.route.owner` is `"issue"` and `property.route.via` is `"urgent"`. Even if the ticket also lists
  `issue` directly after `urgent`, the first route still wins.
- **Source.** `property.sources` holds `Source::Entity("review")`. A local assignment changes the source to the ticket
  and leaves the route intact.

Each contributor must reach the property through its own base or tags, or declare it itself. If only `urgent` inherits
`issue`, then `review` cannot set, clear or require `issue.priority` just because both tags appear on the ticket.
[Resolution](../src/resolve.rs) rejects that contribution with `Error::Undeclared`.

## What a local edit changes

Start with the inherited priority of 5. Each row below follows the preceding row. Read the result after resolving again.

| Operation | `property.local` on the ticket | Effective priority | Source |
| --- | --- | --- | --- |
| No local assignment | `None` | 5 | `review` |
| Assign 0 on the ticket | `Some(Contribution::Set(…))` | 0 | `ticket` |
| Clear the ticket's value | `Some(Contribution::Clear)` | Absent | `ticket` |
| Change the value on `review` to 7 | `Some(Contribution::Clear)` | Absent | `ticket` |
| Restore the ticket's value | `None` | 7 | `review` |

`restore` removes the local contribution. It exposes the current inherited value, even when an ancestor changed while
the clear was in effect. Zero, `false`, an empty string and an empty list all count as present values.

## How a property combines inputs

The declaration selects an `Inheritance` mode. The model keeps the last replacement input available in every mode.

| Mode | Result | Effect of a local clear |
| --- | --- | --- |
| `Replace` (default) | Use the last contribution in visit order. | Mask earlier values. |
| `Local` | Use the receiver's own contribution or a matching child default. | Mask the child default. |
| `Union` | Combine all present lists in visit order, keeping the first occurrence of each distinct item. | Contribute no items. Earlier lists still participate. |

For example, lists `[1, 2]` and `[2, 3, 3]` produce `[1, 2, 3]`. The replacement input stays `[2, 3, 3]`. Union compares
items by [typed equality](value-types.md#equality-and-list-union). It records every present list's source, including a
list that supplied only duplicates. With no present lists the result is absent. One present empty list produces an empty
list.

## Two kinds of default

**Property defaults** are available on request. If `instance.value(&key)?` returns `None`, the caller can ask
`model.default_for(&key)` for a starting value. An explicit property default takes precedence over the declared type's
intrinsic default. The lookup checks the property constraints and leaves the instance unchanged.

**Named child defaults** participate in resolution. The parent groups contributions by child name, then by qualified
property. Later contributions replace only the keys they mention. The caller matches the actual child to the name and
passes the matching `Child` to `resolve_child`.

For `note`, the model considers the child's ancestors first, the parent's scoped defaults next, and the child's own
values last. The ticket supplies 5 through `Source::ChildDefault("review")`. A local 0 wins. The model skips a default
when the matching child lacks that property. Use `edit_child_field` to include the scoped value when copying a composite
for a local edit.

## A calculation changes one snapshot

The caller runs the formula or provider and passes its result to `ResolvedInstance::supply`. The ticket example supplies
10 as a formula result. The effective value becomes 10, its source becomes `Source::Calculated(Calculation::Formula)`,
and the replacement input remains 5. A fresh resolution reads the original inputs again.

There are two places to check errors. An unknown key makes `supply` fail immediately. For a known key, `supply` records
the supplied result, including a provider error or a failed property check. Read `instance.value(&key)` to distinguish a
value, successful absence and failure. Neither absence nor failure falls back to 5. The same property-level error
handling applies when a combined union fails its final constraint.

## Grants and obligations

The [ticket](../examples/ticket.rs) has one `edit` action for `priority` with two grantors. The receiver's `Some(false)`
restriction survives both grants. Requirements retain each contributing owner. A shared ancestor's rule appears once,
while two owners can each declare a rule with the same name.

The caller evaluates rules, checks required values and authorizes the action. See
[the adapter guide](ardent-adapters.md#choose-the-prototype-walk) for the extra checks Ardent makes when a plugin is
unavailable. The [resolution tests](../tests/resolution.rs) cover these cases independently of Ardent.
