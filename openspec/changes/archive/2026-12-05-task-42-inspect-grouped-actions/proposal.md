# Proposal

## Why

TASK-42 makes actions easier to inspect and choose. Today a Rust function can have separate action rows for its name,
visibility and return type, yet pressing `p` on an action in the property viewer does not open its properties.

## What Changes

- Restore `p` on action rows. Show inherited root properties, common action properties and the selected action's own
  properties. Follow a property or child type in an allowed list to its declaration.
- Give each tag's `set-property` an `allowed-properties` list and its `create-node` an `allowed-types` list. Show where
  each choice came from and whether it can run on the selected node.
- In the action list, fold choices under their verb. Enter on a choice opens the corresponding edit or creation draft.
- Give the hosted agent the same structured choices. Continue to check the exact target, revision, arguments and
  permissions when a caller submits a request.

## Capabilities

### New Capabilities

### Modified Capabilities

- `node-tags` defines the common action properties, the two lists and how tags contribute choices.
- `outline-browser` defines navigation from an action to its properties and from a list entry to its declaration.
- `source-actions` defines grouped discovery, selection and invocation in the action list.
- `hosted-agent` defines how an agent discovers choices and submits one for approval.

## Impact

The change touches tag metadata in `ardent-core`, the action and property viewers in `ardent-tui`, and discovery and
request handling in `ardent-cli`. Check the packaged Rust and Markdown declarations against their effective lists. The
existing command arguments and saved per-node restrictions must continue to work. New source edits, a group-wide
permission switch, and changes to the tag's `edit-action` or the outline edit key are outside TASK-42.
