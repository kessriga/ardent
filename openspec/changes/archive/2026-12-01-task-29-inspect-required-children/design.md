## Context

The property viewer already knows the effective declarations of a tag. The open document also contains all child nodes
and their resolved properties. Decision 1 identifies nodes by path, and decision 10 distinguishes repeated sibling names
by position.

## Decisions

Use the same direct-child naming rules in `ardent-core` for composition and inspection. In `ardent-tui`, carry the
owning node while exploring its type or additional tags. Resolve child names against the complete outline and reuse the
child's ordinary property rows, including values supplied by the project. Only a concrete matching child can supply
instance values.

## Risks

A displayed label can be ambiguous among siblings. Preserve concrete node paths in the viewer selection so an unrelated
refresh cannot silently switch the selected child.
