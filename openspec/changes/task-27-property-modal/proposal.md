# Inspect all properties on an outline node

## Why

TASK-27 gives readers access to properties that plugins omit from the inline list. Inspecting one of these values should
take a keystroke and leave the reader’s place in the outline intact.

## What Changes

- Press `p` on an outline node to open a modal listing its properties in document order. Esc returns to the node.
- Use the property list’s configured movement and edit keys in the modal. Show which rows are writable.
- Accept a stored view plugin’s valid edit binding for a hidden property. Editing requires the same field declaration,
  target checks and validation as editing inline.
- Keep property creation, deletion and changes to inline display preferences outside this task.

## Capabilities

### Modified Capabilities

- `outline-browser` gains a modal for inspecting and editing the selected node’s properties.
- `stored-view-properties` allows a plugin to bind a non-inline row to a writable stored field.

## Impact

The change affects browser input, rendering and edit selection in `ardent-tui`, stored binding validation in
`ardent-format`, and the reader guide. It uses the existing property records, plugin interfaces and save path.
