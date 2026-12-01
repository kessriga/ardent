## Context

The CLI already supplies each property value, its declaration key, its edit target, and the node's type and assigned
tags. The property viewer can already resolve a tag's required names to concrete child nodes. The same tag definition
can apply to many nodes with different values.

## Decisions

In `ardent-tui`, keep the full top-level property list. Use qualified declaration keys to show the same values under
their contributing tags. A node's type comes first, followed by assigned tags in assignment order. A declaration
inherited along several paths appears in the first contributing group. Its top-level and grouped rows share the same
edit target. Keep plugin view and computed rows accessible even when they have no tag owner. Keep inline rows in their
existing order.

Use the existing inspection stack for the tag definition. Bind `properties.show_tag` to `t`. Maintain separate
identities for a tag definition, a property declaration and a concrete node property. On return or refresh, recover the
selected row by identity. The editor uses the concrete node and property position for its target.

Give each rendered row a single marker for its current state. Preserve the same prefix while navigating, paging or
editing the row.

## Risks

A property with the same local name as another can belong to a different tag. Grouping by the display label could show
or edit the wrong value. Verification uses the two priority declarations on the example checkbox, a project tag value,
and a type with hidden children.
