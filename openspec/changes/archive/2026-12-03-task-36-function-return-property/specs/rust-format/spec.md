## MODIFIED Requirements

### Requirement: Rust code that is not a node

`use` declarations, `extern crate` items, macro invocations, and the statements and expressions in a function body SHALL
NOT be nodes. Their text SHALL stay in the range of the node that contains them.

#### Scenario: Imports and statements

- **WHEN** `src/main.rs` has `use std::fs;` and `fn main() { let text = fs::read_to_string("a").unwrap(); }`
- **THEN** the function has its four named children, and the statement is visible in the preview of
  `src/main.rs#fn main/body`

### Requirement: Applicable declaration properties

The Rust format plugin SHALL opt a declaration’s written visibility into inline display as `visibility`. It SHALL expose
the declared type on statics, constants and fields, and the assigned type on a type alias, as inline `declared-type`. It
SHALL omit absent or inapplicable values. A function's written return type SHALL appear inline as `return-type` on the
function itself.

#### Scenario: Public static and private field

- **WHEN** the reader opens properties on `pub static EAST_FIELD: Gauge = Gauge::new();` and on a private field
  `count: usize`
- **THEN** `static EAST_FIELD` shows `visibility: pub` and `declared-type: Gauge`, and `count` shows
  `declared-type: usize` inline

#### Scenario: Restricted visibility and inherited visibility

- **WHEN** the reader inspects `pub(crate) enum State { Ready }`
- **THEN** `enum State` shows `visibility: pub(crate)` and its variant `Ready` has no visibility property

### Requirement: Selectable function signature children

Every function definition or signature SHALL contribute four named direct children in source order: `generic-params`,
`params`, `where`, and `body`. Each child SHALL preview its written syntax, including delimiters. Omitted parts SHALL
have an empty preview. The `rust.fn` definition SHALL set both extension permissions to false.

#### Scenario: Inspect a generic function

- **WHEN** the reader expands `pub fn find<T: Lookup>(key: &str) -> Option<T> { todo!() }`
- **THEN** `generic-params/T` previews `T: Lookup` and shows its bound, and `params/key` previews `key: &str` and shows
  its declared type
- **AND** the function shows `return-type: Option<T>` and has no return child
- **AND** `body` previews `{ todo!() }`, and the function retains its visibility and type

#### Scenario: Explicit unit return

- **WHEN** a trait declares `fn first() -> ();` and `fn second();`
- **THEN** the first function shows `return-type: ()` and the second has no return-type value
- **AND** each has an empty `body` child

#### Scenario: Empty function

- **WHEN** the reader opens an untagged `fn ping() {}`
- **THEN** its only direct children are `generic-params`, `params`, `where`, and `body`
- **AND** their previews are respectively empty, `()`, empty and `{}`

#### Scenario: An item in a where clause

- **WHEN** the function is `fn f() where [(); { const N: usize = 1; N }]: Sized {}`
- **THEN** its `where` child contains one predicate and selecting the predicate previews
  `[(); { const N: usize = 1; N }]: Sized`
- **AND** the `const N` node is a direct child of that predicate
- **AND** its `body` previews only `{}`

#### Scenario: A declaration inside a return type

- **WHEN** a function's return type contains an array length with a local constant `M`
- **THEN** the function shows the full written type and contains a selectable `const M` node directly beneath it

### Requirement: Visibility defaults for function parts

The Rust format SHALL set `show-when-empty` to false for `generic-params`, `params`, `where` and `body`. An omitted
part, an empty parameter list and an empty block SHALL count as empty. Spaces and line breaks between empty delimiters
SHALL preserve emptiness. A comment or statement in a part SHALL count as source content.

#### Scenario: Plain function

- **WHEN** the source is `fn ping() {}` and none of its parts has additional content
- **THEN** the browser shows the function without any part rows and its outline model still contains all four part nodes

#### Scenario: Written unit, parameters and a constraint

- **WHEN** the source is `fn ping<T>(x: T) -> () where T: Copy { /* deliberate */ }`
- **THEN** all four part rows appear, including the comment-only body, and the function shows `return-type: ()`

#### Scenario: Hide only empty parts of a signature

- **WHEN** the source is `trait C { fn ping( ) -> (); }`
- **THEN** the browser hides all four part rows and the function shows `return-type: ()` inline when its properties are
  open

### Requirement: Set function visibility and return type

The Rust format plugin SHALL grant `set visibility` and `set return-type` by default on `rust.fn`. A caller SHALL be
able to insert a missing modifier or return annotation and replace a written value. Each input SHALL describe one
property value. Ardent SHALL preserve the body and all source outside the requested property edit. A successful edit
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
