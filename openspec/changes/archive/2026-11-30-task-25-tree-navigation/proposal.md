## Why

Readers want the same keys for both trees. They also need to distinguish the open file while exploring and recognize a
minimized pane by its frame.

## What Changes

- Use `j` and `k` to move through visible tree rows and `h` and `l` to fold and unfold in place.
- Color the open file and the Explorer cursor. Draw a minimized pane as a titled two-row border.

## Capabilities

### Modified Capabilities

- `outline-browser` changes tree navigation and pane rendering.

## Impact

The changes affect the terminal browser, its default keymap and the reader guide.
