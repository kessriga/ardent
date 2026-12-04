# TASK-36 · Inspect an instance

## Why

Inspecting a reviewed Rust function should tell the reader which tag supplied each value and which actions work on this
function. A separate name operation also makes renaming a parameter harder to discover than changing its type.

## What Changes

Group instance properties by contributor. Show concrete children and inherited actions beside their tag’s properties.
Give each action an enabled value that respects the format and any local setting. Give nodes and property declarations a
common name property and use the ordinary set action for a supported name edit.

## Capabilities

### Modified Capabilities

- `outline-browser` presents the concrete instance and its contributors.
- `node-tags` defines the intrinsic name of an entity.
- `source-actions` uses the set operation for writable names.

## Impact

The viewer, Rust format plugin, source action host and hosted agent share these changes. Semantic rename across
references belongs to the workspace-edit work.
