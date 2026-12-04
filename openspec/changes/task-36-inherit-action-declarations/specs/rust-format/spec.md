## MODIFIED Requirements

### Requirement: Set function visibility and return type

The Rust format plugin SHALL declare the visibility property and its set action on `rust.vis-item`. Functions, modules,
structs, unions, enums, traits, fields, statics, constants and type aliases SHALL inherit it. The plugin SHALL offer the
edit where the particular declaration permits a modifier. The `rust.fn` tag SHALL grant `set return-type`. A caller
SHALL be able to insert a missing modifier or return annotation and replace a written value. Each input SHALL describe
one property value. Ardent SHALL preserve the body and all source outside the requested property edit. A successful edit
SHALL require neither a compiling function nor an inferred return expression.

#### Scenario: Write and replace visibility

- **WHEN** a caller sets `visibility` to `pub` on a private function, then sets it to `pub(crate)` using the refreshed
  revision
- **THEN** the function has exactly one visibility modifier, `pub(crate)`, and its attributes, parameters and body keep
  their bytes

#### Scenario: Write and replace the return type

- **WHEN** a caller sets `return-type` to `u32` on `fn reset() {}`
- **THEN** the result is `fn reset() -> u32 {}` and sync reports `return-type: u32` at the original function path
- **AND** setting it to `Result<u32, E>` on the refreshed revision replaces only the type and leaves the body empty

#### Scenario: Return before a where clause

- **WHEN** a caller sets a return type on an eligible function with a written where clause
- **THEN** the annotation appears between the parameter list and the where clause and the existing clause keeps its
  bytes

#### Scenario: Edit a static through the shared prototype

- **WHEN** a caller sets the visibility of the example static `EAST_LADDER`
- **THEN** the edit changes only that static's modifier and the next scan reads the result from
  `rust.vis-item.visibility`

## ADDED Requirements

### Requirement: Rename a written Rust declaration

The Rust format SHALL enable the inherited name action for named items, named fields, enum variants, named generic
parameters and ordinary identifier parameter bindings. It SHALL preserve every byte outside the written name. Fixed
structural children, tuple field types, receivers and destructuring patterns SHALL have no writable name.

#### Scenario: Rename a method in a trait implementation

- **WHEN** a reader or an approved agent sets the name of `fn observe` inside `impl Observe for Gauge` to `measure`
- **THEN** the result path identifies `fn measure`, and the trait declaration and call sites retain their spelling
- **AND** the inherited visibility action stays disabled on the method
