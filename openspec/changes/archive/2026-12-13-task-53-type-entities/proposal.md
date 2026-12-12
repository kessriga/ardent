# TASK-53 · Make value types entities

## Why

A project date and a Markdown deadline need the same property behavior. The value provider can supply their common
prototype once. Separate names for inheritance and stored data let readers distinguish the two in the inspector.

## What Changes

- **BREAKING** Use `base` for direct inheritance and `type` for the value a property holds. Update examples and packages
  without a migration or compatibility aliases.
- Expose built-in and enabled plugin types through the tag catalog. Derive each property's base from its type.
- Leave command execution, date commands and effectful calls to TASK-33.

## Capabilities

### Modified Capabilities

- `node-tags` defines inheritance and the type prototype.
- `ardent-schemas` records bases and property types.
- `plugin-value-types` describes the property prototype and provider metadata.
- `outline-browser` lets readers inspect type entities and follow property bases.
- `rust-format` identifies the base of the Rust rename command.

## Impact

The change affects the core catalog, configuration, structures, package declarations, sync, formulas, terminal browsing
and examples. Existing projects must update their declarations and installed packages.
