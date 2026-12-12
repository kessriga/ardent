# Type entities and property bases

## Context

TASK-53 separates the direct parent of an entity from the data a property holds. Decisions 4, 8 and 11 cover project
storage, verified WebAssembly components and pure formula evaluation.

## Decisions

- In `ardent-core`, use `system.root.base` for the one direct parent. Keep the additional `tags` and qualified names
  unchanged. Use `system.property.type` and `system.argument.type` for data. Preserve source language concepts such as
  Rust's declared type and protocol fields that have independent names.
- Resolve type entities in the core tag catalog. Use the reserved system namespace for built-ins and provider-qualified
  identifiers for plugin types. The type prototype supplies metadata for fields, functions and the property base.
  Compute a declaration's base from its type whenever the declaration is resolved. Never persist a second selector.
- In `ardent-format`, validate the value provider's optional local property prototype and expose metadata without giving
  core a dependency on the runtime. Let the datetime guest declare its own prototype. In `ardent-cli`, install the
  declarations in the same catalog used for sync and browsing. Preserve unavailable values and diagnostics.
- In `ardent-tui`, reuse the inspector's declaration and prototype links. Retain configured type settings when following
  the type link. Expose the provider types when choosing a property type.

## Risks and compatibility

The old inheritance key collides with the new member key. Decode them by owner and reject obsolete forms. Update
fixtures, packages, examples and documentation together. A missing provider must never turn a date into editable text.
