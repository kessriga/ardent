## MODIFIED Requirements

### Requirement: Selectable function signature children

Every function definition or signature SHALL contribute four named direct children in source order: `generic-params`,
`params`, `where`, and `body`. Signature children SHALL preview their written syntax, including delimiters. The body
preview SHALL show the contents between the outer braces at body-relative indentation. Omitted parts SHALL have an empty
preview. The `rust.fn` definition SHALL set both extension permissions to false.

#### Scenario: Inspect a generic function

- **WHEN** the reader expands `pub fn find<T: Lookup>(key: &str) -> Option<T> { todo!() }`
- **THEN** `generic-params/T` previews `T: Lookup` and shows its bound, and `params/key` previews `key: &str` and shows
  its declared type
- **AND** the function shows `return-type: Option<T>` and has no return child
- **AND** `body` previews `todo!()`, and the function retains its visibility and type

#### Scenario: Explicit unit return

- **WHEN** a trait declares `fn first() -> ();` and `fn second();`
- **THEN** the first function shows `return-type: ()` and the second has no return-type value
- **AND** each has an empty `body` child

#### Scenario: Empty function

- **WHEN** the reader opens an untagged `fn ping() {}`
- **THEN** its only direct children are `generic-params`, `params`, `where`, and `body`
- **AND** their previews are respectively empty, `()`, empty and empty

#### Scenario: An item in a where clause

- **WHEN** the function is `fn f() where [(); { const N: usize = 1; N }]: Sized {}`
- **THEN** its `where` child contains one predicate and selecting the predicate previews
  `[(); { const N: usize = 1; N }]: Sized`
- **AND** the `const N` node is a direct child of that predicate
- **AND** its `body` has an empty preview

#### Scenario: A declaration inside a return type

- **WHEN** a function's return type contains an array length with a local constant `M`
- **THEN** the function shows the full written type and contains a selectable `const M` node directly beneath it

### Requirement: Set function visibility and return type

The Rust format plugin SHALL declare the visibility property and its `set-property` action on `rust.vis-item`.
Functions, modules, structs, unions, enums, traits, fields, statics, constants and type aliases SHALL inherit it. The
plugin SHALL offer the edit where the particular declaration permits a modifier. The `rust.fn` tag SHALL grant
`set-property return-type`. A caller SHALL be able to insert a missing modifier or return annotation and replace a
written value. Each input SHALL describe one property value. Ardent SHALL preserve the body and all source outside the
requested property edit. A successful edit SHALL require neither a compiling function nor an inferred return expression.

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

### Requirement: Edit the method receiver and simple parameter bindings

The Rust format SHALL give a written method receiver the type `rust.receiver` derived from `rust.parameter`. It SHALL
expose the receiver’s written form as `receiver-form` and select its `set-property` action as the primary edit. On
simple parameter bindings the plugin SHALL expose the Boolean `binding-mutable`. Receivers and destructuring patterns
SHALL have no binding mutability edit.

#### Scenario: Change a method receiver

- **WHEN** a reader or agent changes `&self` to `&'a mut self` and then to `self: Box<Self>`
- **THEN** each edit returns the same node path ending in `params/self` and preserves the other parameters, the body and
  attributes outside the receiver form
- **AND** the explicitly typed receiver also exposes its written `declared-type`

#### Scenario: Change a binding independently of its reference type

- **WHEN** a reader or agent sets `binding-mutable` to true on `buffer: &mut Vec<u8>`
- **THEN** the parameter becomes `mut buffer: &mut Vec<u8>`
- **AND** setting it to false restores `buffer: &mut Vec<u8>`
