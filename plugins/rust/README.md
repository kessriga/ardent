# Rust format plugin

A Rust function has five named parts in source order: `generic-params`, `params`, `return`, `where` and `body`. Expand a
function to see the parts that contain code. Expand `generic-params` for one `rust.generic` node per type, lifetime or
const parameter. Expand `params` for one `rust.parameter` node per input, including a method's receiver. Select `return`
to preview the arrow and its single written type.

Expand `where` for one `rust.where-predicate` node per constraint, in source order. For example,
`where T: Read + Send, U: Write` has two children. Select either to preview its source. A local item declared inside a
predicate appears under that predicate. Items declared in the body appear under `body`.

All five parts set `show-when-empty` to false. The outline hides omitted clauses, empty parameter lists and empty
blocks. For example, `fn ping() {}` has no visible parts, while `fn ping() -> () { /* ready */ }` shows `return` and
`body`. Each part keeps its node path and source range. A project can show empty parts by setting
`show-when-empty: true` on their type in `tag-extensions`.

Both extension permissions on `rust.fn` are false. A project can add a child or a property to a function through an
additional tag.

## Create a function

Select an inline module such as `mod engine { ... }` or an inherent implementation such as `impl Engine`.
`create rust.fn reset` inserts `fn reset() {}` before its closing brace. The name must be a Rust identifier and can use
a raw spelling such as `r#type`. The plugin checks for an existing function or constant with that name in the block. In
a module it also checks local statics and tuple or unit struct constructors. A declaration such as `mod engine;` has no
body in the current file.

An inherent implementation has type `rust.inherent-impl`. A trait implementation such as `impl Default for Engine` has
type `rust.trait-impl` and offers no function creation. Both types derive from `rust.impl` and share the structural kind
`impl`. Use the refined names for exact type comparisons.

## Set a function property

Set `visibility` on a function to insert or replace a written modifier such as `pub` or `pub(crate)`. Functions in a
trait declaration or a trait implementation inherit their visibility.

Set `declared-type` on the function's `return` child to insert or replace one written Rust type. For example, applying
`set declared-type u32` to the return child of `fn reset() {}` produces `fn reset() -> u32 {}`. The action preserves the
function body. Both actions are available by default.

## Parser limitation

This component uses tree-sitter-rust 0.24.2. Its grammar rejects Rust 2024 items marked `safe` inside an `unsafe extern`
block, including the valid declaration `unsafe extern "C" { pub safe fn f(); }`.

When the grammar rejects a file, `ardent sync` reports its path, line and character column. Sync keeps its last good
structure, continues with other files and exits with status 1. A file that has never parsed successfully has no
structure.
