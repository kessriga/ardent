# Design

## Context

The [AOM](../../../AOM.md#value-inheritance) describes the intended model. Today `TagDefinitions` selects the last
provider in prototype order and collects commands separately. The CLI fills missing display rows from prototypes. The
list editor starts from the displayed value. With a union, saving that draft would copy inherited items into the
receiver. The current inheritance preview also assumes that a local field ends inheritance.

Decision-4 keeps authored values in project configuration and per-source views. Decision-11 selects CEL and requires
bounded evaluation. The embedded evaluator currently accepts a string result at the host boundary and treats an empty
string as absence for Range. That convention cannot distinguish absence from a stored empty String in general.

## Goals / Non-Goals

Keep one definition of each effective value across the Inspector, inline rows, formulas and action checks. Keep the
receiver, declaring owner and contributors distinct. Preserve the existing direction of dependencies. The CLI uses
`ardent-core`, `ardent-format` and `ardent-tui`. Core stays independent of the terminal and plugin runtime.

Keep the existing source and view writers, action grants, named child defaults and template behavior. A formula cannot
grant write access. This change introduces no separate inheritance setting or new type of plugin.

## Decisions

### Resolve the two intrinsic properties directly

In `ardent-core`, declare `value` and `formula` on `#system.property`. Bind the first to the typed local contribution of
the qualified property on the selected receiver. Repeated reads of its `value` refer to that same storage. Resolve the
second by fixed replacement along the property's own prototype hierarchy, including its type's `property-base`. Looking
up an expression by evaluating another expression would recurse.

Keep three states for either input. Under replacement a missing input follows the provider and an explicit clear masks
it. False, zero, empty text and an empty list are all values. Use the existing field and ownership data for values. Give
`MemberDefinition` and `PropertyDefinition` in `ardent-core` the corresponding formula override states. Resolve an
inherited formula on demand so the declaration continues to follow changes to its prototype.

### Combine typed contributions once

Use `TagDefinitions::visit_prototypes` in `ardent-core` to visit the base and assigned tags in their existing order,
ancestors first, each owner once. Include the receiver's own contribution last. Preserve the current precedence of named
child defaults. Never use a property's default as an implicit response to a clear or a formula result.

Replacement uses the last owned contribution, including an explicit clear. Union uses `ValueType::list_items`, typed
item identity and `collect_list` to preserve the first occurrence and retain contributor identities separately. A shared
ancestor counts once. Preserve all local occurrences, even if the effective list hides duplicates. With no list
supplied, return absence. An explicitly supplied empty list contributes a present list. Keep the existing command
catalog and titles, combine references by qualified ID and check the underlying action again before invocation.

Reuse these operations for direct built-in calls and calls within CEL. Ordinary replacement must remain available during
core lookup without starting Wasmtime for each field. Dispatch the two standard expressions directly to core. For a
custom expression, the CLI supplies the results of those operations to the embedded evaluator. This avoids implementing
prototype traversal in the guest. Keep raw contributions separate from effective property reads so an ancestor's
calculated result cannot count a shared input twice.

### Evaluate custom formulas in the receiving context

Extend the property evaluation plan in `ardent-cli` and the existing CEL host in `ardent-format`. Share resolution
between browsing and fresh write checks. The `computed` guest binds `this` to the current property and exposes
`this.value`, `replace(this)` and `union(this)`. Read the local slot directly even when the effective result differs.
For tag receivers, supply their own property context. Preserve existing node, children, descendant and plugin inputs
where available. A missing input that an expression reads is an error.

Extend the existing dependency analysis to distinguish intrinsic reads from effective reads. Detect cycles by receiver
and qualified property, including dynamic reads. Retain the current per-document evaluation budget, provider isolation
and diagnostics. Validate the result against the declared type and constraints. A formula that returns absence cannot
satisfy a required property. Keep existing edit validation for required values.

Use an explicit optional result inside the existing success/error boundary in `wit/computed/computed.wit`,
`guests/computed` and `ardent-format`. Preserve typed list items across that boundary. Only a final CEL `null` indicates
successful absence. A missing map key, failed provider or invalid type remains an error. Rebuild the embedded component
with the host. The public format plugin interface stays unchanged.

### Keep the editor tied to the receiver

Carry the local input and effective display separately in `ardent-core` property edit data. In `ardent-tui` show the
local row even when the effective result is absent. An ordinary replacement list can still start from its inherited
contents. A union editor works on local items only. An inherited item stays visible when its local duplicate is removed.
A custom result has no general inverse, so edit its writable local input directly.

Declare `@restore-value` on `#system.property`. In `ardent-cli`, recheck the selected owner, permission, formula,
constraints and original local state before writing. Restoration removes an override. Clearing records explicit absence.
A formula edit targets the declaration, and a value edit targets the receiver. Remove the Boolean toggle's detachment
preview and bulk writes. Keep unrelated confirmations, stale edit checks and recoverable publication.

## Risks / Trade-offs

- A receiver may lose a previously visible item after a formula edit. Preserve the stored contribution so restoring the
  expression recovers the previous behavior without a data migration.
- A derived row may share a name with a writable field. Resolve the writer by receiver and declaration identity, and
  keep existing read-only sources and computed outputs protected.
- The same displayed list can result from different contributions. Compare the local state at save time even when the
  display has not changed.

## Migration Plan

Keep schema 1. The following declarations distinguish an inherited formula, a cleared formula and an expression.

| Declaration | Meaning | Result with local 4 and inherited 3 |
| --- | --- | --- |
| Omit `formula` | Inherit the prototype's formula | 4 under the default `replace(this)` |
| `formula: null` | Clear the formula | 4 from local storage |
| `formula: "null"` | Evaluate a CEL expression that returns absence | Unset, with 4 still stored |
| `formula: "this.value * 2"` | Calculate from the local value | 8, with 4 still stored |

Read legacy false as cleared and ordinary true or omission as inherited replacement. Map the corresponding
`system.property.inherit-value` prototype field to intrinsic formula ownership. Preserve existing `computed`
expressions, their lexical owners and templates. Treat an existing expression and a new competing declaration on the
same owner as a conflict. Keep one authored expression per owner and update its existing location on edit. Preserve
existing detached values and absence markers. Opening and syncing alone must leave authored files intact.

Deploy readers before saving new syntax. To roll back, restore the previous declarations from version control while
preserving unrelated local edits. Replacement and local-only settings can also be expressed with the old Boolean. Union
and arbitrary formulas cannot be represented by that flag.
