# Edit list-valued properties

## Why

TASK-48 lets readers maintain lists where they inspect them. Today a reader can choose `done` from a saved declaration
but cannot rename that choice, see who uses it, or safely replace it.

## What Changes

- Edit individual items in writable lists in the property viewer, including fixed choices on project-tag and node-local
  declarations and assigned tags on a node. Append with `a`, edit with `e` on an item and remove the selected item with
  `d`.
- Rename a project or node-local property from its declaration and preserve values stored under its old name.
- Declare ordered lists of String, Boolean, Integer, Number, Tag or Reference items on project tags and nodes. Keep
  typed YAML sequences and let an entity edit its inherited list as a local copy.
- Rename a fixed choice everywhere that uses the same declaration. Removing a choice that would invalidate saved values
  offers a replacement or cancellation.
- **BREAKING** An empty fixed `allowed-values` list permits every otherwise eligible value, including in existing
  projects. An action or reference picker with no eligible targets still offers none.
- Add the `@unset-value` action, bound to `x` on a selected property in the viewer or inline. It sets a writable
  optional property to its validated local default.
- **BREAKING** An explicit unset leaves the entity with its own default value. An inherited value tracks its provider
  until an edit detaches it. Disabling value inheritance warns before permanently unlinking affected entities.
- Clear or restore a custom tag's color. Keep concrete Boolean values for `required`, `inline`, `inherit-value` and
  `enabled`.
- Preserve values from a removed tag under their qualified property keys. Reapplying the tag reveals the same saved
  values.
- Let a value type declare and edit its own settings. Integer supplies optional inclusive `min` and `max`. The same
  bounds apply to items in a list of Integer.
- Report browser errors in the bottom message bar. Keep the last action list visible while a property save refreshes the
  node.

## Capabilities

### New Capabilities

All requirements extend existing capabilities.

### Modified Capabilities

- `outline-browser` covers list drafts, fixed-choice pickers, unset, replacement and confirmation.
- `node-tags` covers typed membership, declaration identity, assigned tags and value ownership.
- `ardent-schemas` covers durable ownership and recoverable updates across configuration and view entries.

## Impact

The change spans the core property model, terminal property controls and CLI persistence. Existing files containing
empty fixed lists change meaning on upgrade. The project needs durable evidence that an entity owns an empty value,
including after a cache rebuild. Authored files, caches and recovery records use schema 1. The recovery record
identifies a property edit by its pending writes.

TASK-32 can use the same type settings interface when it adds plugin-defined types and operations. TASK-47 retains
project tag creation, the tag catalog and the outline shortcut.
