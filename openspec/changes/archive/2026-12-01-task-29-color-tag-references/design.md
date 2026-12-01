## Context

The outline already uses the colors from each node's tag assignments. The property viewer has separate rendering paths
for single-line rows and selected, wrapped values. The inline outline only dimmed read-only properties while a property
cursor was active.

## Goals / Non-Goals

Recognize tag references throughout the browser. Preserve navigation, wrapping, editing and existing property labels.

## Decisions

Use tag identity from the property tree in `ardent-tui` and the palette in `ardent-core`. Keep text that happens to
match a tag neutral unless the row represents a tag, a declared child or a qualified property. Apply the same color
ranges to clipped and wrapped text. Use the node's edit targets to choose the base style for inline properties.

## Risks / Trade-offs

Several tags can appear in the same row. Color each identifier separately so markers and separators still communicate
selection and editability. Refresh the colors along with tag definitions when the project palette changes.
