# Show tree connectors in every foldable tree

## Why

TASK-65 helps readers follow a row back to its parent. In a long branch, blank indentation gives no clue whether another
sibling follows below the screen.

## What Changes

- Draw a short arm `├─` when another sibling follows and an elbow `└─` for the last or only child. Continue `│` through
  descendants while a sibling still follows at that level.
- Use the same connectors in Explorer, file outlines, Tags, the Commands catalog, both settings outlines, inline
  properties, the Inspector, action lists and foldable previews of edits and agent plans.
- Use the space already reserved for indentation. Keep the selection cursor, fold markers and labels in place. Hide the
  outermost guides first when space runs short.

In this Explorer example, the line beside `source.rs` leads down to `tree.rs`. The elbow shows that `source.rs` is the
last file in `render/`.

```text
  ▾ src/
  ├─▾ render/
  │ ├─description.rs
> │ └─source.rs
  └─tree.rs
```

## Out of Scope

This change leaves folding, navigation, editing and approval behavior intact. It adds no settings or key bindings. Flat
lists, source text and plain-text transcripts keep their current layout.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `outline-browser` defines how every foldable tree draws connectors as rows appear, disappear, wrap or scroll.

## Impact

The change affects rendering in `ardent-tui`, terminal tests in `ardent-tui` and `ardent-cli`, and the browser guide. It
requires no new dependencies, plugin changes or changes to stored data.
