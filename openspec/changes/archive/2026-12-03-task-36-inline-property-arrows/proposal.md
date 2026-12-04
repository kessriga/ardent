## Why

The editable property marker points down even when the node already shows its properties.

## What Changes

Show a gray ⇧ while the inline list is open and ⇩ while it is closed.

## Capabilities

### Modified Capabilities

- `outline-browser` indicates the open state of each node’s editable inline properties.

## Impact

The outline row renderer and its tests use the existing per-node list state.
