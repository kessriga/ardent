## Why

TASK-29 currently shows a whole tag definition when a reader unfolds a type on a node. A declaration and an actual value
can have the same name, leaving the reader unsure which one applies to the selected node.

## What Changes

- Keep the full list of supplied values. Unfold the type or an assigned tag to see which values and children it
  contributes.
- Use `t` on a tag reference to open its definition. Keep `p` for inspecting a property declaration and Esc for
  returning.
- Give expandable rows one disclosure arrow and leaves one circle.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `outline-browser` groups supplied node values and gives tag definitions their own navigation action.

## Impact

The property viewer, its keyboard bindings and its reader guide change together. Stored tags, values, format plugins and
node paths retain their existing formats.
