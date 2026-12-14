# Context menu for nodes and properties

## Why

TASK-34 lets readers find commands where they work. Today the property picker shows one command at a time, and readers
need to know the shortcuts for commands on an outline node.

## What Changes

- Open a searchable dropdown with `>` on a selected node, inline property or property in the modal.
- Show each applicable command's title and qualified ID. Filter as the reader types. Move with Ctrl+j/Ctrl+k or the
  arrow keys.
- Use Enter to run the highlighted command through the existing command interface. Keep the property modal open
  underneath the menu. Esc closes only the menu and preserves the selection.
- Keep the browser responsive during discovery and discard results for obsolete selections.

The command line in TASK-35, new commands, grouping, favorites and usage ranking are out of scope. The read-only
Commands catalog, action list and direct shortcuts keep their current behavior.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `outline-browser` gains a context menu for the selected node or property.

## Impact

The change affects keyboard bindings, input handling, rendering and command dispatch in `ardent-tui`, browser tests and
the reader guide. It extends the TASK-33 command interface in `ardent-core` to validate fields discovered during
creation previews. It reuses existing dropdown settings and requires no new dependency, plugin contract or storage
format.
