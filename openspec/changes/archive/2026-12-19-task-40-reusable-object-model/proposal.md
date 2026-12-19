# TASK-40 · A reusable Rust object model

## Why

Today a caller needs Ardent's tag catalog and view types to answer a simple question about a property, such as who
declared it and which ancestor supplied its value. TASK-67 needs those answers independently of the browser, and a Rust
application should be able to get them for its own types.

## What Changes

- Add `ardent-model`, a standalone workspace crate. Give Ardent and external callers one public API for properties,
  named children, action declarations, requirements and rules. Report the declaring owner, first direct contributor and
  sources of each effective value separately.
- Give the model its own `Value` and extensible `ValueType` trait. Support built-in values, native Rust structs,
  composite types declared from data at runtime and types supplied through adapters.
- Use one prototype graph for entities and value types. A property declared as `Person` can hold an `Employee` that
  inherits from `Person` through `base` or `tags`. Check the concrete type's full constraints and retain its identity
  and fields through an in-memory serialization round trip.
- Demonstrate the API in a standalone example before migrating production callers. Compare both paths against the
  TASK-64 baseline as each caller moves over.

## Capabilities

### New Capabilities

- `object-model` specifies what an independent caller can declare, assign, resolve and inspect in memory.

### Modified Capabilities

- `outline-browser` clarifies that the first direct contributor keeps the group even if a later tag declares the
  property. This corrects one TASK-64 grouping case while preserving the edit target.

## Impact

This extends phase 1 of DOC-3 with the type system agreed in TASK-40. `ardent-core` will depend on `ardent-model` and
adapt existing declarations and values. The change reaches the host and guest workspaces, the Inspector, creation,
action discovery, computed property inputs and the fast test gate.

Runtime declarations and serialized examples stay in the model API. This change adds no project syntax or file
migration. Schema 1, plugin interfaces, commands, permissions and recovery records stay compatible. DOC-3 and DOC-4
leave formula analysis, project evaluation without the browser, action authorization and publication outside the model.
