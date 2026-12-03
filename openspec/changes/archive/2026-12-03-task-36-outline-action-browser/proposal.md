## Why

Selecting a folded list makes neighboring properties move. The action list repeats long node paths and leaves the reader
to scroll past every argument to reach the next action.

## What Changes

Keep list summaries on one row and mark outline nodes that have writable inline properties. Move action discovery to the
outline, give each action a foldable row, and use `o` for child creation.

## Capabilities

### Modified Capabilities

- `outline-browser` changes the property summary, inline edit indicator and default child creation key.
- `source-actions` changes the action browser and its default key.

## Impact

The terminal browser, personal keymap and reader guide reflect the new controls.
