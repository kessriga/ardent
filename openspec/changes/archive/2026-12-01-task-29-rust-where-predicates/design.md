## Context

The pinned Tree-sitter Rust grammar has a `where_clause` node containing one `where_predicate` per constraint. Ardent
already uses the function's `generic-params`, `params` and `return` groups to distinguish generic declarations, inputs
and the return type.

## Decisions

In the Rust format guest, match each predicate directly inside a named function's where clause. Use the predicate as
both the outline node and its label. The query engine normalizes whitespace for the label, preserves the original byte
range for the source preview and nests declarations by containment.

## Verification

Check a trait signature and a function definition. Verify predicate order, compound bounds, multiline previews, and a
local constant beneath its predicate. Exercise the released component through sync.
