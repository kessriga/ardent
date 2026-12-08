# Proposal

## Why

TASK-47 lets a reader discover and assign a tag while working on a node. Today the reader can edit assignments, but
defining a tag requires editing project configuration, and the hosted agent cannot propose that definition.

## What Changes

- Open a tag outline with temporary shortcut `T`. Group every known tag by source and use the outline’s existing
  navigation, property viewer and editing commands.
- Use `t` on a node to assign an existing tag or create and assign one inline. A new tag starts with type `#system.tag`.
  Any existing tag can serve as its type and supply required properties.
- Allow project tag renames and confirmed deletions. Show the use count before deletion, repair direct type references
  and retire saved values owned by the deleted tag.
- Open Add Property with an empty name field and offer independent copies of declarations across the project, including
  built-in and plugin properties. Extend the stored member types to preserve those copies.
- Give the hosted agent the same project tag creation and validation through its reviewed plan.
- **BREAKING** In dropdowns, plain `j` and `k` enter text. Ctrl+j/Ctrl+k and Down/Up select prefix matches. Show full
  tag names and default to seven visible suggestions.

- **BREAKING** Qualify the six built-in tags and their properties with `system.`. Migrate stored references so projects
  can reuse the short names.
- Append contributing prototypes from a tag definition's property viewer.

## Capabilities

### New Capabilities

### Modified Capabilities

- `outline-browser` covers the tag outline, inline assignment and completion across dropdowns.
- `node-tags` covers tag types, assignment, rename and deletion.
- `ardent-schemas` covers explicit project tag types and compatibility with existing declarations.
- `hosted-agent` covers preview, approval and execution of project tag creation.

## Impact

The change touches the core tag model, project configuration and stored view entries, CLI host operations, hosted-agent
plans, TUI outline and dropdowns, and personal browser settings. It uses the existing project file locations. A general
command interface, edits to installed plugin declarations, and agent commands for rename or deletion are outside
TASK-47.
