## Why

TASK-29 aligns the braces in Rust body previews. A reader selecting the whole function still sees indentation from the
enclosing modules after the first line.

## What Changes

Show a whole Rust function relative to its first line. For `morning::entries` in the shift-log example, this places the
declaration and closing brace at the left edge.

## Capabilities

### Modified Capabilities

- `outline-browser` uses relative indentation for whole Rust function previews.

## Impact

The change is confined to the Source pane. File previews and stored byte ranges retain their current behavior.
