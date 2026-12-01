# Design

## Context

Decision-1 anchors per-node values, decision-4 defines the per-source layout, and decision-8 defines the format
component boundary. TASK-28 already carries declaration keys through the property editor.

## Goals / Non-Goals

Supply metadata for each declaration, preserve node-local values, and restore the active row when returning from
inspection. The inspector reads declaration metadata. Project authors continue to edit declarations in YAML.

## Decisions

- `ardent-core` defines `#property` as a child of `#root`. The latter declares the optional string `description`. Each
  declaration is an entity whose type is `property`. It inherits `value-type` and `visible`, and owns their values.
- Visit the node type, then additional tags in assignment order. Visit direct bases from left to right before the tag's
  own declarations. Emit a common declaration once on its first visit. Append stored view and computed rows in their
  existing relative order.
- `ardent-format` reads optional documentation from format components. `ardent-cli` joins native, project, and built-in
  metadata by declaration key. Legacy text providers and string templates declare String. CEL formulas declare Dyn
  because their result type can depend on their inputs. Reorder display rows with their edit targets after evaluating
  formulas.
- `ardent-tui` opens the inspector from a selected property. Esc returns to the preceding selection. A primitive value
  has no children. Bound navigation by declaration identity when metadata describes itself.

## Risks / Trade-offs

Moving an editable row can redirect a save if its target keeps the old position. Exercise the second priority through
the reordered list and confirm the other value survives.
