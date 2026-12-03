## Why

Shortcut hints take space even when the reader knows the keys. The action list already leaves a space before its hints.

## What Changes

Start each browser session with hints hidden. Use `?` to show or hide them in the reading panes, property viewer and
action list. Align their left inset.

## Capabilities

### Modified Capabilities

- `outline-browser`: Shortcut visibility and inset.
- `source-actions`: The action list uses the same visibility setting.

## Impact

The browser keymap, terminal rendering and keyboard reference change.
