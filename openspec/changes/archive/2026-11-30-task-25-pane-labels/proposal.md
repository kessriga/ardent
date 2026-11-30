## Why

The shortcut list takes rows away from the document. The focused pane already has a colored border, and a minimized pane
only needs room for its name.

## What Changes

Remove the shortcut list. Give pane labels one extra border dash, use color to mark focus and show each minimized pane
as one labeled horizontal line.

## Capabilities

### Modified Capabilities

- `outline-browser`: change the pane titles, minimized layout and shortcut display.
- `ardent-layout`: keep the keymap reference in the reader guide.

## Impact

The change affects browser rendering, reader documentation and terminal tests.
