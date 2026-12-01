# Rust functions

## MODIFIED Requirements

### Requirement: Item nodes

Each of these items SHALL be a node of the kind in parentheses: module (`mod`), impl block (`impl`), trait (`trait`),
function or function signature (`fn`), struct (`struct`), enum (`enum`), union (`union`), constant (`const`), static
(`static`), type alias or associated type (`type`), `macro_rules!` macro (`macro`), and extern block (`extern`). An item
at any depth SHALL be a node, also an item inside a function body.

#### Scenario: Structure of the spec example

- **WHEN** a sync scans the Rust example of the spec `ardent-schemas`, under "Structure nodes"
- **THEN** the outline has the nodes `src/engine.rs#struct Engine` and `src/engine.rs#struct Engine/files`
- **AND** the nodes `src/engine.rs#impl Engine`, `src/engine.rs#impl Engine/fn run`, and
  `src/engine.rs#impl Engine/fn reset` have the kinds, ranges, and fingerprints of the example

#### Scenario: Declared module

- **WHEN** `src/lib.rs` has the line `mod engine;`
- **THEN** the outline has the node `src/lib.rs#mod engine` with the kind `mod`

#### Scenario: Function inside a function body

- **WHEN** the function `fn run` in `src/lib.rs` defines a function `fn step` in its body
- **THEN** `fn step` has the node path `src/lib.rs#fn run/body/fn step`

### Requirement: Nesting of items

An item SHALL be a child of the nearest other node whose range contains it, as defined by the "Parent by containment"
rule in the `outline` spec. This includes items declared inside a function parameter's type. An item at the top of the
file SHALL be a child of the root node.

#### Scenario: Function in an inline module

- **WHEN** `src/lib.rs` has `mod tests { fn helper() {} }`
- **THEN** the function has the node path `src/lib.rs#mod tests/fn helper`

#### Scenario: Items of a trait

- **WHEN** `src/scan.rs` has `trait Scan { type Output; const LIMIT: usize; fn scan(&self) -> Self::Output; }`
- **THEN** the outline has the nodes `src/scan.rs#trait Scan/type Output`, `src/scan.rs#trait Scan/const LIMIT`, and
  `src/scan.rs#trait Scan/fn scan`

#### Scenario: A constant in a function parameter's type

- **WHEN** `src/lib.rs` contains `fn f(input: [u8; { const N: usize = 1; N }]) {}`
- **THEN** the constant has the node path `src/lib.rs#fn f/params/input/const N`

### Requirement: Rust code that is not a node

`use` declarations, `extern crate` items, macro invocations, and the statements and expressions in a function body SHALL
NOT be nodes. Their text SHALL stay in the range of the node that contains them.

#### Scenario: Imports and statements

- **WHEN** `src/main.rs` has `use std::fs;` and `fn main() { let text = fs::read_to_string("a").unwrap(); }`
- **THEN** the function has its five named children, and the statement is visible in the preview of
  `src/main.rs#fn main/body`

### Requirement: Selectable function signature children

Every function definition or signature SHALL contribute five named direct children in this order: `generic-params`,
`params`, `return`, `where`, and `body`. Each child SHALL preview its written syntax, including delimiters or return
arrow. Omitted parts SHALL have an empty preview. The `rust.fn` definition SHALL set both extension permissions to
false.

#### Scenario: Inspect a generic function

- **WHEN** the reader expands `pub fn find<T: Lookup>(key: &str) -> Option<T> { todo!() }`
- **THEN** `generic-params/T` previews `T: Lookup` and shows its bound, and `params/key` previews `key: &str` and shows
  its declared type
- **AND** `return` previews `-> Option<T>` and shows `declared-type: Option<T>`
- **AND** `body` previews `{ todo!() }`, and the function retains its visibility and type

#### Scenario: Explicit unit return

- **WHEN** a trait declares `fn first() -> ();` and `fn second();`
- **THEN** both functions have a `return` child and an empty `body` child
- **AND** only the first return previews `-> ()` and shows `declared-type: ()`

#### Scenario: Empty function

- **WHEN** the reader opens an untagged `fn ping() {}`
- **THEN** its only direct children are `generic-params`, `params`, `return`, `where`, and `body`
- **AND** their previews are respectively empty, `()`, empty, empty and `{}`

#### Scenario: An item in a where clause

- **WHEN** the function is `fn f() where [(); { const N: usize = 1; N }]: Sized {}`
- **THEN** its `where` child previews the clause and contains the selectable `const N` node
- **AND** its `body` previews only `{}`

### Requirement: Written properties of signature parameters

The Rust format plugin SHALL opt each input’s written type into inline display, including an explicit receiver type. It
SHALL label a receiver `self` and omit its `declared-type` property for shorthand forms. A const generic SHALL show its
`declared-type`. A type or lifetime parameter with bounds written on the parameter SHALL show them as `bound`.

#### Scenario: Compare receivers

- **WHEN** the reader inspects methods declared with `&mut self` and `self: Box<Self>`
- **THEN** each has a `params/self` node that previews the entire receiver declaration
- **AND** only the second receiver shows `declared-type: Box<Self>`

#### Scenario: Lifetime and const generic

- **WHEN** a function declares `<'a, const N: usize>`
- **THEN** its `generic-params` child contains selectable children labeled `'a` and `N`
- **AND** `'a` has no inline properties and `N` shows `declared-type: usize`
