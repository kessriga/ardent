## Context

The viewer already edits inline visibility through a property's qualified declaration. A tag definition shows its color,
description and effective empty-node default. Project configuration supports these fields and can override a format
tag's empty-node default through `tag-extensions`.

## Goals / Non-Goals

Edit presentation settings from the viewer. Keep existing ownership rules for descriptions and colors. Preserve node
data and format packages.

## Decisions

Resolve each edit in `ardent-core`. Property descriptions belong to the qualified member even when reached through an
inheriting tag. An empty-node edit sets the default on the selected tag. Show which tag currently supplies the value so
the reader can tell what they are overriding.

Use the declaration viewer and draft editor in `ardent-tui`. Supply a row for a missing editable description and preview
a valid draft color before the reader saves it. Write settings with the existing atomic project configuration editor in
`ardent-cli`. Use the same typed validation as a configuration reload.

## Risks / Trade-offs

A tag color may be hard to distinguish against the current theme. A preview lets the reader check it and cancel.
Empty-node edits can hide a selected row, so refresh must preserve a reachable outline selection. Existing per-node
overrides continue to take precedence.
