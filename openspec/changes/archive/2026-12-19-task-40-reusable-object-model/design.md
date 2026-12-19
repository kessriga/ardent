# Design for TASK-40

## Context

See the [proposal](proposal.md) and [object model scenarios](specs/object-model/spec.md). DOC-3 section 1 asks for a
small public API, a worked example and a caller map before production changes. TASK-40 retains its four original checks
and adds checks 5 through 19 for the type system and integration. DOC-4 assigns each decision to one owner.

Today `TagDefinitions` in `ardent-core` knows project configuration, format declarations and built-ins. Its
`visit_graph` already visits a shared ancestor once. Other methods combine the results, often discarding the contributor
after selecting a value. The Inspector reconstructs groups separately. The existing `tags::ValueType` enum also parses
Ardent references, operations and formulas. Moving these types wholesale would pull Ardent's storage and expression
conventions into every caller.

## Goals / Non-Goals

**Goals.** Let an independent caller resolve typed members and inspect their origins. Let Ardent keep its current public
entry points while they delegate those same decisions to the model. Compare observable behavior with TASK-64 at
`3129f972`.

**Non-goals.** TASK-66 and TASK-68 own Common Expression Language (CEL) analysis. TASK-67 owns evaluation of project
snapshots without terminal rows. TASK-69 and TASK-70 own action execution and publication. This proposal leaves DOC-4's
question about general transition policy open. Type validation checks a value. It cannot authorize an edit.

## Decisions

### Put the public model below core

Dependency arrows point from a consumer to its dependency.

```text
ardent-cli ------> ardent-core ------> ardent-model <------ independent caller
ardent-tui ------> ardent-core
ardent-format ---> ardent-core
guest crates ----> ardent-core
```

The [ticket example](../../../../crates/ardent-model/examples/ticket.rs) uses this public interface from
[`ardent-model`](../../../../crates/ardent-model/README.md). The [spec](specs/object-model/spec.md) defines the results
callers can rely on.

| Public operation | Input and observable result |
| --- | --- |
| `Model::register` | Bind a qualified type entity to a `ValueType` implementation. Reject duplicate identities. |
| `Model::declare` | Add an `Entity` with an optional base, ordered tags, declarations and contributions. A runtime type supplies typed fields as data. |
| `walk` | Visit each ancestor once, preserving the first route. The caller selects the edges and handles unavailable providers. |
| `Model::resolve` and `resolve_child` | Resolve a receiver and any named-child defaults into a `ResolvedInstance` or a structural error. |
| `ResolvedInstance::supply` | Attach a formula or provider result to the snapshot. Keep the local, replacement and union inputs intact. |
| `ResolvedInstance::property` | Look up a `MemberId` by declaring owner and local name. Return the declaration, route, local contribution, effective result and origins. |
| `ResolvedInstance::children` and `actions` | Inspect named children and defaults, action targets, grantors and local settings. Expose requirements and rules with their owners. |
| `Model::assign` and `restore` | Validate a local value or remove an override on an in-memory receiver. An explicit clear is a separate contribution. |
| `Value::native` and `Model::fields` | Borrow the exact registered Rust representation or inspect the fields of the concrete type. |
| `Model::edit_field` | Validate a complete replacement and install a local contribution only if it passes. |
| `Model::encode` and `decode` | Exchange a property and its concrete value between catalogs that know the declarations. |

Keep a model per catalog. Register declarations before resolving references so input order does not impose a new
restriction on forward references. Validate unknown names and cycles before returning results. Use structured errors
with the offending owner, member or type and underlying cause. A single global registry would mix independent projects
and complicate tests.

### Share the graph, distinguish the relationships

An entity has at most one immediate `base`. Walk the base first, then each contributing tag in order, then the receiver.
Carry the direct root along each route. Use an active path to detect cycles and a separate visited set for shared
ancestors. Keep the existing iterative walk so a deep hierarchy does not consume the call stack.

Key properties and fields by declaring owner and local name. Key an action choice by action and target, a child by name
within its parent, and a rule by owner, optional action and local name. Keep the first route when a declaration
reappears. Accumulate all distinct grantors and requirement owners. Another grant cannot erase a precondition. Short
names and display labels cannot substitute for these identities.

A type is an entity with a registered value implementation. A candidate is assignable to a declared type when their
identities match or the candidate reaches the declared type through the graph. Only registered value types can be
assignment targets. An ordinary tag contributes members without becoming a value type. Structural comparisons would
accept an unrelated record with matching fields.

Check the declared type's prototype chain even for an empty property. Within one resolution, reuse each type's checked
prototype order and inherited field declarations across properties, defaults, contributions and combined lists. Include
types reached through fields, list items and concrete subtypes. Check each distinct property prototype when a property
first selects it. Check every payload and apply each property's own constraints. Recursive fields are valid, but a cycle
in any prototype chain fails resolution. Allow forward references until resolution. Check each list's item type against
the lists it inherits, including those reached through ordinary tags. When an inherited list requires a different item
type, walk the concrete item's ancestors once and reuse the set for the remaining checks on that list. A narrower item
type on a descendant cannot repair an invalid ancestor.

Each ancestor can set, clear or require only properties reachable from that ancestor. Another tag on the receiver cannot
extend that scope. Track the referenced owners in prototype order. Each contributor inherits the owners visible to its
direct parents. Siblings share their parent's set of owners until a branch adds an owner or merges another set. The
receiver can use every declaration in the result.

Check the receiver's prototype graph and the declaring owner's reachability before an edit. For default lookup, encoding
and decoding, start the same check at the declaring owner. A missing ancestor or cycle invalidates the declaration even
when the property's type is valid.

Keep `property-base` separate from this ancestry test. The declared type selects the property's prototype, even when it
holds a subtype. Ardent continues to supply `#system.type` as the base for its built-in and plugin types and
`#system.property` as the default property prototype. A runtime subtype can reach the type root through another type.
The [Ardent Object Model](../../../../AOM.md) currently describes fields defined in the implementation language. Extend
that account to cover runtime field declarations. Keep the built-in and plugin rules in `node-tags` intact.

### Keep the concrete value intact

Use one extensible `ValueType` trait for the type's validation, equality, parsing, formatting, intrinsic default and
field access. Pair each registered implementation with its Rust representation. Hide heterogeneous storage inside
`ardent-model`. A `Value` carries its qualified type identity and an owned payload. A checked native read can borrow a
`Money`. Reading an employee as a person exposes inherited fields through the model. It cannot turn a Rust `Employee`
reference into a Rust `Person` reference.

One composite implementation interprets runtime field declarations. Two runtime types can use the same Rust
representation and have distinct identities. Resolve inherited fields once per type, retain their qualified owners and
check required fields, types and inherited constraints along with the concrete type's own constraints. Each native
ancestor checks descendants through `ValueType::validate_subtype`. The default uses the same Rust representation. An
ancestor can check shared fields instead when a descendant uses a different representation. Check the receiving
property's constraints before accepting the value. Check a field edit against the field declaration before calling
`replace_fields`. Read the field back from a rebuilt native value and reject any change to the requested type or
presence. Validate the complete replacement before installing a local contribution. Per-field inheritance would let a
later ancestor edit change an already overridden composite.

`Model::equal` validates both operands, including their nesting depth, before comparing them. Nested comparisons and
list union can compare items directly because the model has already checked their containing values.

For the in-memory round trip, encode the property identity, declared and concrete type identities and the concrete
payload. Preserve nested typed fields. Decode against the caller's registered declarations, check assignability and
validate the full payload before returning it. Test unknown identities, incompatible types and malformed data. Use
stable model names in the encoding. Rust process identifiers and formatted display text cannot recover subtype identity.
Limit nesting to 31 value levels including the outer value. Each record level can add four JSON containers, and the
property envelope also needs space within the reader's limit of 128. Apply the limit during validation so that the model
can read every value it writes. Encode runtime records and declared lists structurally. Other native types supply their
own formatter and parser, even when they store data in a vector or map. Reject payloads that use the wrong encoding for
their type. This encoding has no role in reading or writing `.ardent/`.

### Resolve contributions before presentation

In `ardent-model` a caller can omit a local contribution, clear it explicitly or supply a typed value. An effective
result can be present, absent or failed. Preserve a clear's origin. Restoring inheritance removes the override so the
next read can inherit again.

- Replacement takes the last contribution, including an explicit clear. For a single Ardent field, search the resolved
  routes backwards and stop at the first set or clear. Union combines raw lists in order and uses typed item equality.
  In a Number list, `1` and `1.0` identify the same item. Index items by concrete type and equality key when available.
  For a runtime record, pair each qualified field name with the field's concrete type and equality key in field order.
  `List` and Ardent's list adapter opt into ordered item equality. For these lists, use the concrete type and key of
  each item in order. Repeat for nested lists and records. A custom list can supply its own key or rely on its equality
  implementation. If any field or item lacks a key, compare the containing values by typed equality. Check the combined
  result against property constraints and retain the original local lists.
- Merge named-child defaults by child and property. Ardent selects matching children and eligible declarations. For
  replacement, a local contribution wins over the scoped default, then the child's prototype value. A scoped default can
  still apply when a property has no inheritance formula. `Model::edit_child_field` resolves that same scoped value
  before replacing a composite.
- Offer an explicit property default before the type's fixed intrinsic default only when requested. An invalid default
  yields an error. Empty text and lists are present even where required-value checks reject them.
- Expose local, replacement and union inputs. Accept a calculated value, absence or error from the caller without
  invoking an evaluator or changing the inputs. Formula lookup itself uses fixed replacement. A successful absent result
  cannot trigger a fallback. Keep failures on the affected member so unrelated reads still work.

### Work through a ticket

The example in `crates/ardent-model/examples/ticket.rs` uses the public crate as a client. A ticket has a base with no
priority and two tags in order, `urgent` and `review`. Both inherit `issue`. They supply 3 and 5 for `⁘issue.priority`.
The second tag declares its own priority. The result before any local edit is as follows.

| Member | Declaring owner | First direct contributor | Value source | Effective value |
| --- | --- | --- | --- | --- |
| `⁘issue.priority` | `issue` | `urgent` | `review` | 5 |
| `⁘review.priority` | `review` | `review` | `review` | 2 |

Set `⁘issue.priority` locally to 0. Its first route stays `urgent` and its value now comes from the ticket. Restore it
to recover 5. Show the same distinction on a shared `note` child. Give both tags the same action choice, disable it
locally and inspect both grantors. Supply a calculated result directly to show its origin.

Register a native `Money` for an inherited budget. Define `Employee` from data with base `Person`, tags `Contactable`
and `Taxpayer`, and a local `employee_id`. Assign Ada with ID 42 to a `Person` property. After the round trip the caller
can still read 42 and inspect the inherited fields. A plain person cannot fill an employee slot. These two examples
exercise native access and runtime typing through the same interface.

### Adapt current callers

Keep the Ardent adapter in the `tags` module of `ardent-core`. Its current `ValueType` enum and `DeclaredType` handle
existing selectors, bounds and wire spellings. Convert those declarations to model identities. Keep `FieldValue`,
`DeclarationValue`, `ViewEntry`, action requests, YAML and reference syntax in core. Use the existing provider host in
`ardent-format` for validation and operations. For example, the host checks DateTime fields and supplies canonical text
or a provider error. The Range adapter exposes its two integer fields directly. Resolving a declaration must never
instantiate a plugin.

Ardent calls the same walk and contribution operations as `Model::resolve` on its existing catalog. This lets a caller
borrow declarations and work with one property at a time. It avoids building another catalog for each node. A caller
that needs an independent catalog can register an Ardent value type with `TagDefinitions::register_value_type`. This
preserves the order of contributing tags, including project extensions. Optional applications stay inactive. Declare the
referenced prototypes and register each list's item type too. For a bounded integer or integer list, register
`kind.unconfigured()` and keep `kind` on the Ardent property to check its bounds. Registration rejects configured types
before changing the catalog.

The list adapter preserves Ardent's JSON arrays and uses the model's item comparisons. Reject plain array formatting
when it would erase a subtype. Keep the concrete types in the model's encoding. Use JSON number formatting for
floating-point values so a value such as `1.0` passes the same property checks after decoding. For the same reason,
reject raw `Unsigned` values that fit in `i64` and range strings that differ from the parsed range's spelling.
`Model::parse` normalizes these inputs before validation.

For inspection and field validation, skip unavailable providers and report incomplete resolution. Continue checking
known computed fields. The Inspector skips unresolved branches at any depth and keeps the first known route to each
declaration. Determine the catalog group and reference marker together from the known contributing prototypes. A command
keeps its `>` marker even if it also inherits an action. Permission checks validate every contributing prototype before
accepting a match. Only callers that display action declarations need a list of grantors.

| Current caller | Decision delegated to `ardent-model` | Responsibility retained by Ardent |
| --- | --- | --- |
| `tags.rs` and `tags/metadata.rs` | Ordered prototypes, property keys, identities and origins | Map built-ins, extensions, deferred tags and optional applications |
| `tags/type_entities.rs`, `tags/values.rs` and `tags/defaults.rs` | Registered type identity, property prototype and default selection | Map selectors and provider metadata and validate project references |
| `tags/formula.rs`, `browse/computed/inputs.rs` and `browse/properties.rs` | Local, replacement and union values | Bind source and stored facts, run CEL and format rows |
| `tags/child_defaults.rs`, `tags/creation.rs` and `sync/views/defaults.rs` | Child declarations and defaults by qualified property | Match actual children, check eligibility and prepare drafts |
| `tags/requirements.rs` and `tags/rules.rs` | Membership and contributing owners | Validate formula inputs and enforce requirements and rules |
| `action_declarations`, `sync/views/action_tags.rs` and `sync/actions/choices.rs` | Choices by action and target with their grantors | Read local restrictions and verify assignments, format support, current permissions and revision |
| `ardent-tui` Inspector `DirectGroups` | Declaration owner and first route | Render groups and preserve root, local and view entry identities |

These boundaries preserve Backlog decisions 1, 2 and 4 for anchors, sync and storage. Decisions 8 and 11 keep component
execution and CEL in their current hosts. Decision 12 keeps source writes under host control.

## Risks / Trade-offs

- **Optional applications could grant actions.** Preserve separate inputs for inspecting all declarations and resolving
  actual contributions. Keep optional edges in cycle checks. Test the deferred provider case in
  `property_lookup_follows_every_type_and_tag_once`.
- **A directly assigned owner can change a group.** The TASK-64 comparison showed that the Inspector placed
  `⁘issue.priority` under `#issue` even when `#urgent` inherited it first. The maintainer chose the first route
  specified by `outline-browser`. Group under `#urgent` in that order and under `#issue` in the reverse order. Keep the
  edit target and declaring owner unchanged.
- **Repeated conversion can add work.** Share catalog declarations across receivers. Check the TASK-64 fixtures for
  extra walks, provider starts or formula evaluations. Avoid caching instance values across revisions.
- **Old projects could lose data.** Compare stored bytes and reopened values, including detached tags, explicit clears
  and separate view entries. Keep the in-memory subtype example outside project serialization.

## Migration Plan

1. Capture the TASK-64 comparisons and add the standalone crate and example. Review the API, example and caller map
   before moving production code, as DOC-3 requires.
2. Switch callers by responsibility. Compare old and new results in tests on the same inputs, including errors. Remove
   each displaced lookup once its comparisons pass. Never publish an edit twice for comparison.
3. Build both workspaces and verify the existing guest and project contracts. On a mismatch, retain the previous caller
   until the difference is understood. Revert an isolated adapter change if necessary. No data migration or recovery
   rewrite is needed.
