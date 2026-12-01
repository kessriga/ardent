## Context

The scanner already supplies five named children, exact source ranges and stable node paths. Decision 1 uses those paths
for anchors. Decision 8 gives each format plugin responsibility for its own syntax. The browser already has separate
actions for navigating the outline and inspecting a property declaration.

## Goals / Non-Goals

Readers can see the parts of a function that carry information and explore the tag definitions behind values. Empty
nodes remain addressable. This change adds no source edits or migration of stored links.

## Decisions

1. Filter rows when building the browser tree. Use the existing node indices for properties, source previews and
   anchors. Retain the visible ancestors of a child so it stays reachable through keyboard navigation.
2. Let a format describe its empty syntax. Rust declares that an empty parameter list and empty block consist of their
   delimiters and optional whitespace. The written unit return is a type in its own right.
3. Keep the identity of the selected value and the declaration of its property separate. Opening a tag value shows the
   definition supplied by the active format or project. Opening a list shows its entries in order. Recursion stops on
   references that are already open along the current path.
4. Keep root defaults, type defaults and authored property values in the existing tag model. Values read from project
   files follow the normal Boolean validation.

## Risks / Trade-offs

Filtering rows by index could send the cursor or a property edit to a different node after refresh. Tests use adjacent
visible and hidden nodes and preserve the original indices. Inspector rows also need stable identities when tags are
added, removed or reordered.
