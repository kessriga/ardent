# Spec Delta

## MODIFIED Requirements

### Requirement: Create a named associated function

Creating `rust.fn` SHALL require the new function's `system.root.name`. The Rust plugin SHALL validate the whole value
as one Rust function identifier. For an eligible inherent implementation it SHALL insert a private associated function
with the supplied name, no parameters, no explicit return type and an empty body. It SHALL reject a name already used by
an explicit function or associated constant in the selected block.

#### Scenario: Insert into one of two inherent impls

- **WHEN** two inherent impls for different types appear in one file and a caller runs
  `create-node rust.fn --name reset` on the second
- **THEN** the second block gains `fn reset() {}` and sync shows a direct `rust.fn` child there
- **AND** the first block, existing comments, attributes and source outside the insertion keep their original bytes

#### Scenario: Use a raw identifier

- **WHEN** a caller supplies the valid Rust identifier `r#type` in an empty inherent impl
- **THEN** the inserted function is spelled `fn r#type() {}`

#### Scenario: Reject invalid or conflicting arguments

- **WHEN** the name is missing, contains Rust source beyond an identifier, collides with an explicit function or
  associated constant in that block, or the request includes an unexpected property
- **THEN** the caller receives the reason and Ardent preserves the source bytes

### Requirement: Create a free function in an inline module

The Rust plugin SHALL grant `create-node rust.fn` to `rust.mod` and offer function creation when the selected module has
an inline body. It SHALL apply the same name and initialization checks as for an associated function, insert a private
free function immediately before the closing brace and preserve surrounding bytes. It SHALL reject a name used by a
function, constant, static, tuple struct or unit struct declared directly in that body.

#### Scenario: Create in a nested module

- **WHEN** a caller runs `create-node rust.fn --name report` on `mod morning` within `mod log`
- **THEN** sync exposes `fn report` as a direct child of `mod morning` and sibling modules keep their source bytes

#### Scenario: Select an external module declaration

- **WHEN** a caller selects `mod morning;` in a source file
- **THEN** discovery offers no function creation and a submission leaves both files untouched
