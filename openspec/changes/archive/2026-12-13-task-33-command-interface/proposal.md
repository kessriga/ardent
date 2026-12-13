# TASK-33 · Commands on nodes and properties

## Why

A reader can rename a Rust declaration and evaluate a date formula, but callers lack a shared way to discover and run
commands on a selection. Moving a deadline by one day should use the same validation and permissions as editing it.

## What Changes

- Let Ardent and plugins supply commands. Resolve them on the selected node or property through `⁘system.root.commands`.
- Let plugin commands ask for input, present results and request review through asynchronous Wasmtime host calls.
- Route semantic rename and structural creation through the existing action host. Keep source permissions and review.
- Let datetime commands compute a new value with the existing pure functions and submit one ordinary property edit.
- Distinguish a pure `Formula` from an action's single `Operation` call.
- **BREAKING** Display command references with `>` in Commands. Action references retain `@`.

The context menu (TASK-34), command line (TASK-35), application-wide async migration (TASK-52) and user-authored command
implementations are out of scope.

## Capabilities

### New Capabilities

- `commands` defines discovery, invocation, interaction and approval on a selected target.

### Modified Capabilities

- `node-tags` defines the command prototype, inherited membership and action calls.
- `outline-browser` distinguishes commands from the actions they invoke and routes the rename shortcut.
- `plugin-value-types` defines how the datetime provider offers edits on writable properties.

## Impact

The change spans the core catalog, Wasmtime host, plugin contracts, datetime guest, CLI and terminal browser. Existing
source action IDs, grants, agent requests, stored dates and pure CEL functions keep their meanings.
