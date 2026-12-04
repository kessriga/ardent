## ADDED Requirements

### Requirement: Remove an atomic Rust subtree

The Rust format plugin SHALL support deletion wherever it can remove a written node and its complete subtree in one edit
while preserving the surrounding Rust syntax and unrelated bytes. It SHALL include the annotations attached to the item
by the outline and any separators needed at the deletion boundary.

#### Scenario: Remove an annotated function

- **WHEN** a reader deletes a function with attached outer documentation, an attribute and a written body
- **THEN** all three disappear with the function, and an adjacent unrelated comment, sibling declaration and call site
  retain their original bytes

#### Scenario: Remove a container

- **WHEN** a reader deletes an impl containing two methods, a struct containing fields, or an inline module containing
  items
- **THEN** the complete declaration and its descendants disappear together and the surrounding items survive

#### Scenario: Remove a field with a separator

- **WHEN** a reader deletes the middle field from `struct Point { x: i32, y: i32, z: i32 }`
- **THEN** the resulting struct contains the original first and last fields in order, separated by one comma

#### Scenario: Remove the sole where predicate

- **WHEN** a reader deletes the only predicate from a written function `where` clause
- **THEN** the `where` node survives as an empty clause and any trailing predicate comma disappears
- **AND** any ordinary comment between the keyword and predicate keeps its original bytes

## MODIFIED Requirements

### Requirement: Refine implementation block types

The Rust format plugin SHALL give an inherent implementation the type `rust.inherent-impl` and a trait implementation
the type `rust.trait-impl`. Both SHALL derive from `rust.impl` and preserve the structural kind, label, node path and
source range. Only the inherent subtype SHALL declare and support `create-node rust.fn` for a block with a body.

#### Scenario: Distinguish two implementations for the same generic type

- **WHEN** a file contains `impl<T> Engine<T> {}` and `impl<T> Default for Engine<T> {}`
- **THEN** their type tags are `rust.inherent-impl` and `rust.trait-impl` respectively and only the first offers
  creation

### Requirement: Create a named associated function

The Rust plugin SHALL accept exactly one argument after `rust.fn`, the function name. It SHALL validate the whole
argument as one Rust function identifier. For an eligible inherent implementation it SHALL insert a private associated
function with the supplied name, no parameters, no explicit return type and an empty body. It SHALL reject a name
already used by an explicit function or associated constant in the selected block.

#### Scenario: Insert into one of two inherent impls

- **WHEN** two inherent impls for different types appear in one file and a caller runs `create-node rust.fn reset` on
  the second
- **THEN** the second block gains `fn reset() {}` and sync shows a direct `rust.fn` child there
- **AND** the first block, existing comments, attributes and source outside the insertion keep their original bytes

#### Scenario: Use a raw identifier

- **WHEN** a caller supplies the valid Rust identifier `r#type` in an empty inherent impl
- **THEN** the inserted function is spelled `fn r#type() {}`

#### Scenario: Reject invalid or conflicting arguments

- **WHEN** the name is missing, contains Rust source beyond an identifier, collides with an explicit function or
  associated constant in that block, or the request includes another argument
- **THEN** the plugin returns the reason and Ardent preserves the source bytes

### Requirement: Create a free function in an inline module

The Rust plugin SHALL grant `create-node rust.fn` to `rust.mod` and offer the named function signature when the selected
module has an inline body. It SHALL apply the same identifier and argument checks as for an associated function, insert
a private free function immediately before the closing brace and preserve surrounding bytes. It SHALL reject a name used
by a function, constant, static, tuple struct or unit struct declared directly in that body.

#### Scenario: Create in a nested module

- **WHEN** a caller runs `create-node rust.fn report` on `mod morning` within `mod log`
- **THEN** sync exposes `fn report` as a direct child of `mod morning` and sibling modules keep their source bytes

#### Scenario: Select an external module declaration

- **WHEN** a caller selects `mod morning;` in a source file
- **THEN** discovery offers no function creation and a submission leaves both files untouched

### Requirement: Doc comments and attributes

Outer attributes and doc comments on outlined declarations, including fields, variants and parameters, SHALL be direct
children in source order with kinds `attribute` and `doc-comment`. The declaration SHALL start at its first annotation.
Blank lines and ordinary comments SHALL preserve attachment. Ordinary comments SHALL have no nodes. Inner attributes and
doc comments SHALL belong to the enclosing scope.

#### Scenario: Recognize Rust annotation spellings

- **WHEN** an outlined declaration has an outer attribute (`#[...]`) or outer doc comment (`///` or `/** */`)
- **THEN** each appears under the declaration
- **AND** inner attributes (`#![...]`) and inner doc comments (`//!` or `/*! */`) appear under their enclosing scope

#### Scenario: Documented struct

- **WHEN** a file starts with `/// The engine.`, `#[derive(Debug)]` and `pub struct Engine;` on successive lines
- **THEN** the struct starts at byte zero and its first two children are the doc comment and the attribute

#### Scenario: Edited doc comment

- **WHEN** only the doc comment of `fn run` changes
- **THEN** the function fingerprint changes

#### Scenario: Ordinary comment between a doc comment and its item

- **WHEN** `/// Runs it.` and `fn run() {}` have an ordinary comment between them
- **THEN** the function starts at the doc comment and owns it as its first child

#### Scenario: Ordinary comment between an attribute and its function

- **WHEN** an ordinary comment precedes `#[cfg(any())]` and another ordinary comment separates it from `fn hidden`
- **THEN** removing the function removes the attribute and the intervening comment, preserves the preceding comment, and
  leaves the next function's bytes intact

#### Scenario: Delete one annotation

- **WHEN** a reader deletes the first attribute of an indented method with an ordinary comment before its signature
- **THEN** the method survives, its range starts at its next annotation or signature, and the comment keeps its bytes

#### Scenario: Attribute on a tuple field

- **WHEN** a file contains `struct Id(#[serde(skip)] pub u64);`
- **THEN** the field starts at its attribute and contains that attribute as a child

#### Scenario: Document a module from the inside

- **WHEN** an inline module begins with `//! Engine.` and `#![allow(unused)]` before its first item
- **THEN** both are direct children of the module in source order
