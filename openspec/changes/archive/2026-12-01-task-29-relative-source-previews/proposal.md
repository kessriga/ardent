## Why

TASK-29 fixed indentation for two Rust node types. Selecting the documented `Gauge` struct still puts the comment at the
left edge and the declaration four columns further right. Other formats can return ranges with the same shape.

## What Changes

Calculate preview indentation from the source range for every format. Apply the same rule to nested declarations,
Markdown items and future format plugins. Preserve the layout of a delimited group with a closing delimiter on its own
line.

## Capabilities

### Modified Capabilities

- `outline-browser` defines relative indentation once for all source-backed nodes.

## Impact

Only display in the Source pane changes. The plugin interface, stored ranges and files keep their current behavior.
