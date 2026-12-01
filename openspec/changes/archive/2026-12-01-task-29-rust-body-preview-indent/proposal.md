## Why

TASK-29 previews a Rust function body starting at its opening brace. The following lines retain the function's file
indentation, so its closing brace appears further right.

## What Changes

Show a Rust function body relative to its enclosing function's indentation. Keep the loop or other nested code indented
within the body.

## Capabilities

### Modified Capabilities

- `outline-browser` displays relative indentation for Rust function bodies.

## Impact

Only the Source pane's presentation of `rust.body` changes. File contents, node ranges, and previews of other node types
keep their existing behavior.
