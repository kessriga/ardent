## Decisions

Both trees use their existing visible-row actions for vertical movement. Dedicated fold and unfold actions leave
selection in place. Existing relationship actions remain available for personal bindings. Explorer has no default arrow
bindings. Outline retains its arrow shortcuts and bracket sibling shortcuts.

The open file uses cyan. Moving the Explorer cursor away marks its new row in yellow while the open file keeps its
color. The selection marker remains visible on terminals with limited color.

A minimized pane uses a titled border with no body. When the document area has fewer than three rows, keep at least one
row for the active pane.
