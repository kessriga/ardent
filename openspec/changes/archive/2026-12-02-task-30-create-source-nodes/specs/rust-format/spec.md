# Rust format

## ADDED Requirements

### Requirement: Refine implementation block types

The Rust format plugin SHALL give an inherent implementation the type `rust.inherent-impl` and a trait implementation
the type `rust.trait-impl`. Both SHALL derive from `rust.impl` and preserve the structural kind, label, node path and
source range. Only the inherent subtype SHALL declare and support `create rust.fn` for a block with a body.

#### Scenario: Distinguish two implementations for the same generic type

- **WHEN** a file contains `impl<T> Engine<T> {}` and `impl<T> Default for Engine<T> {}`
- **THEN** their type tags are `rust.inherent-impl` and `rust.trait-impl` respectively and only the first offers
  creation

### Requirement: Create a named associated function

The Rust plugin SHALL accept exactly one argument after `rust.fn`, the function name. It SHALL validate the whole
argument as one Rust function identifier. For an eligible parent it SHALL insert a private associated function with the
supplied name, no parameters, no explicit return type and an empty body. It SHALL reject a name already used by an
explicit function or associated constant in the selected block.

#### Scenario: Insert into one of two inherent impls

- **WHEN** two inherent impls for different types appear in one file and a caller runs `create rust.fn reset` on the
  second
- **THEN** the second block gains `fn reset() {}` and sync shows a direct `rust.fn` child there
- **AND** the first block, existing comments, attributes and source outside the insertion keep their original bytes

#### Scenario: Use a raw identifier

- **WHEN** a caller supplies the valid Rust identifier `r#type` in an empty inherent impl
- **THEN** the inserted function is spelled `fn r#type() {}`

#### Scenario: Reject invalid or conflicting arguments

- **WHEN** the name is missing, contains Rust source beyond an identifier, collides with an explicit function or
  associated constant in that block, or the request includes another argument
- **THEN** the plugin returns the reason and Ardent preserves the source bytes
