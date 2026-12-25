# Rust format plugin

A Rust function has four named parts in source order. Expand `generic-params` for one `rust.generic` node per type,
lifetime or const parameter. Expand `params` for one node per input. A method’s receiver has type `rust.receiver`, which
inherits from `rust.parameter`. The function's `return-type` property shows the type written after `->`.

Expand `where` for one `rust.where-predicate` node per constraint, in source order. For example,
`where T: Read + Send, U: Write` has two children. Select either to preview its source. A local item declared inside a
predicate appears under that predicate. Items declared in the body appear under `body`.

All four parts set `show-when-empty` to false. The outline hides omitted clauses, empty parameter lists and empty
blocks. Both `fn ping() {}` and `fn ping() -> () {}` have no visible parts. The latter has a `return-type` property with
the value `()`. Each part keeps its node path and source range. A project can show empty parts by setting
`show-when-empty: true` on their type in `tag-extensions`.

Both extension permissions on `rust.fn` are false. A project can add a child or a property to a function through an
additional tag.

## Attributes and documentation

Expand a declaration to see its outer attributes and doc comments in source order. Each is a child you can select and
delete individually. Inner attributes and doc comments appear under their enclosing scope.

Deleting the declaration also removes ordinary comments between its first attached annotation and the declaration. An
ordinary comment above the first annotation stays in the file.

## Create a function

Select an inline module such as `mod engine { ... }` or an inherent implementation such as `impl Engine`.
`create-node rust.fn --name reset` inserts `fn reset() {}` before its closing brace. The name must be a Rust identifier
and can use a raw spelling such as `r#type`. The plugin checks for an existing function or constant with that name in
the block. In a module it also checks local statics and tuple or unit struct constructors. A declaration such as
`mod engine;` has no body in the current file.

An inherent implementation has type `rust.inherent-impl`. A trait implementation such as `impl Default for Engine` has
type `rust.trait-impl` and offers no function creation. Both types derive from `rust.impl` and share the structural kind
`impl`. Use the refined names for exact type comparisons.

## Create other Rust nodes

Select a file, inline module or written function body to add an item. Select an inherent implementation, trait or extern
block to see the items it accepts. A trait method starts as a signature. A function in a module starts with an empty
body.

Select a braced struct, union or braced variant to add a named field. For example,
`create-node rust.field --name count --declared-type u32` adds `count: u32`. Select a tuple struct or tuple variant to
add a field by type alone, such as `create-node rust.field --declared-type u32`. Select an enum to add a variant.

Create a union with `create-node rust.union --name Bits --field-name word --declared-type u32`. This inserts
`union Bits { word: u32 }`. To set a saved property on the field, use its name in the path, such as
`--word/review.priority 3`.

Use the function’s `params`, `generic-params` and `where` parts to add an input, generic parameter or predicate. A
method with no receiver also offers `rust.receiver`. Select a declaration to attach an outer attribute or doc comment.
At the file root or inside a written function body, the same actions create inner annotations.

Fields, statics, constants, type aliases and const generics expose `declared-type` when they have a written type. On a
type or lifetime generic, set `bound` to replace its bounds or supply the first bound.

## Set a function property

Set `visibility` on a function to insert or replace a written modifier such as `pub` or `pub(crate)`. Functions in a
trait declaration or a trait implementation inherit their visibility.

Set `return-type` on the function to insert or replace its written return type. For example,
`set-property return-type u32` on `fn reset() {}` produces `fn reset() -> u32 {}`. The action preserves the function
body. Both actions are available by default.

## Reorder declarations

Use `>rust.move` to move a method or associated function into another inherent `impl` block for the same type in the
same crate. Ardent checks generic arguments and bounds and shows any changes to parameter names in the preview. It keeps
the source block even when empty.

For a trait method, associated type or associated constant, select the declaration on the trait and choose another trait
in the same crate. Moving `Engine::reset` to `Control` transfers each override to the matching `Control` block. The
picker and the agent list the affected implementations for each destination, including those that inherit a default
without a source edit. For example, moving a default from `Circle: Shape` to `Shape` can give rectangles the method. A
required member needs a definition for every destination implementation.

Ardent refuses the move if any source implementation lacks a match, even for a default. It checks signatures, calls,
methods used as function values, qualified paths and trait objects. It can substitute equivalent parameter names, but it
keeps existing generic bounds and supertraits. Ardent can replace a private import used only for the moved method. It
keeps shared imports. It refuses a move when it cannot rule out a change to another call, including calls inside macros
or conditional code. Select a member inside a trait implementation only to reorder it among its siblings.

Move a declaration before or after a sibling using `move-node`. At file scope, in a module, or in a function body, the
sibling can have a different item kind. The same action reorders trait, impl and extern members, struct and union
fields, enum variants and their fields, parameters, generics, where predicates and attached annotations. A declaration
carries its outer doc comments, attributes and descendants. Existing call sites keep their spelling. A Rust method's
receiver must stay first and lifetime parameters must precede type and const parameters.

## Edit a parameter

Select `self` and press `e` to edit the receiver as written, for example `&mut self`, `&'a self` or `self: Box<Self>`.
The `set-property receiver-form` action preserves the node path and the rest of the method.

For a simple parameter such as `buffer: &mut Vec<u8>`, set `binding-mutable` to `true` to obtain
`mut buffer: &mut Vec<u8>`. Set it to `false` to remove the binding’s `mut`. Use `declared-type` to change the borrowed
type. Receivers and destructuring patterns have no binding toggle.

## Parser limitation

This component uses tree-sitter-rust 0.24.2. Its grammar rejects Rust 2024 items marked `safe` inside an `unsafe extern`
block, including the valid declaration `unsafe extern "C" { pub safe fn f(); }`.

When the grammar rejects a file, `ardent sync` reports its path, line and character column. Sync keeps its last good
structure, continues with other files and exits with status 1. A file that has never parsed successfully has no
structure.
