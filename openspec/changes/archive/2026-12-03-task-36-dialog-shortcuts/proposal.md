## Why

The action list is narrow for inspecting arguments. Its navigation hints and the property editor’s hints use different
conventions. The default agent key is easy to confuse with the action-list key.

## What Changes

- Show keymap-aware hints on the bottom border of the focused Outline or Source pane.
- Widen the action list and use the configured property navigation keys in both lists.
- Open Ask agent with `g`, present steps as bullets and use `q` to leave the window outside text entry.

## Capabilities

### Modified Capabilities

- `source-actions`: Action-list width, navigation and shortcut hints.
- `outline-browser`: Compact property editor hints.
- `hosted-agent`: Agent review presentation and keyboard controls.

## Impact

The terminal browser, its tests and the keyboard reference change. Existing personal shortcut overrides still apply.
