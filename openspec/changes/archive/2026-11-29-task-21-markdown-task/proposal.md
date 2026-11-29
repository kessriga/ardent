# Proposal

## Why

TASK-21 lets a reader see a deadline beside a Markdown checkbox while keeping the source usable in any Markdown editor.
The outline already shows the checkbox state. A stored view entry gives the deadline a durable home.

## What Changes

- Add the `markdown-task` stored view plugin. An enabled copy contributes an optional deadline to the checkbox named by
  the entry’s anchor.
- Let a stored view plugin opt into inline properties. Ardent supplies the entry’s fields, the anchored node’s format,
  and the source properties for that node.
- Demonstrate the feature with a stored entry for `notes.md`. Editing deadlines belongs to TASK-22. Computed properties
  and dashboards are outside TASK-21.

## Capabilities

### New Capabilities

- `stored-view-properties` covers how enabled stored view plugins contribute named properties to anchored nodes.
- `markdown-task` covers the deadline field and its display on Markdown checkbox items.

### Modified Capabilities

- `ardent-layout` includes the stored view package in release installation and updates.

## Impact

The change adds a WebAssembly component, its package, and a host call. The CLI joins stored entries to the current
outline and passes the combined properties to the existing browser. The existing view file schema, Markdown scanner
interface, and Tab binding suffice.
