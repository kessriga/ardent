# Proposal

## Why

TASK-28 lets two tags declare different priorities. Readers need to see where each priority comes from, what it means,
and what kind of value it accepts.

## What Changes

Show inherited properties in inheritance order. Let the reader inspect a property's declaration with the property-list
key. Give all entities an optional description through `#root`, and declare the value type and inline visibility of a
property on `#property`.

## Capabilities

### Modified Capabilities

- `node-tags` defines the metadata of a property declaration and the shared description field.
- `ardent-schemas` defines project YAML for that metadata.
- `outline-browser` orders the list and lets the reader inspect a selected declaration.
- `format-components` supplies descriptions for format-owned declarations.

## Impact

The core model, format host and bundled plugins supply declaration metadata to the browser. The existing per-source view
envelope and node paths still identify authored values. Command dispatch, a schema editor and plugin-defined value types
remain separate tasks.
