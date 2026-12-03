## Context

A format’s child layout gives each child a name. The tag catalog cannot determine the child’s type from that name. A
concrete source node already carries a type from its scan.

## Goals

Resolve the catalog’s empty-node Boolean before a source instance exists. Keep an authored override distinct from the
value that an editor displays.

## Decisions

Let a format optionally declare the type of a named child. Rust declares the four function parts from the same list that
defines their layout. The host checks these declarations when it loads the plugin and checks the corresponding children
during a scan.

Resolve `show-when-empty` from scoped parent defaults first and then from the child type. Use the root default for a
child with no declared type. Saving and clearing continue to target only the field in the project configuration. An
explicit value on an individual node keeps its precedence.

Prefix the displayed title according to the selected subject. A child-default title marks its parent tag with `#`. A
concrete node keeps its own label. The glyphs affect presentation only.
