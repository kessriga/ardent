## Context

The example declares `children: [review]` on `#review`. Applying it to a function adds a child named `review`.

## Goals / Non-Goals

Distinguish the colored tag from the node it contributes. Preserve the child's identity and navigation.

## Decisions

In `ardent-tui`, use the row's semantic role to style it. Only tag references receive their tag color. Concrete children
can be tracked by node index without storing another copy of their names.

## Risks / Trade-offs

A tag and child can still share a name. The row label and the color distinguish the two.
