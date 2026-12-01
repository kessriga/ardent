## MODIFIED Requirements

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
- **THEN** its `where` child contains one predicate and selecting the predicate previews
  `[(); { const N: usize = 1; N }]: Sized`
- **AND** the `const N` node is a direct child of that predicate
- **AND** its `body` previews only `{}`

## ADDED Requirements

### Requirement: Select individual function where predicates

For each predicate in a function definition or signature's where clause, the Rust format SHALL emit one direct
`rust.where-predicate` child in source order. The label SHALL show the full predicate with normalized whitespace. The
source preview SHALL preserve the written predicate and exclude its separating comma.

#### Scenario: Inspect compound bounds in a signature

- **WHEN** a trait method declares `where T: Read + Send, U: Write`
- **THEN** its `where` node has two selectable children labeled `T: Read + Send` and `U: Write`
- **AND** selecting the first previews both bounds together

#### Scenario: Omit the where clause

- **WHEN** a function omits its where clause
- **THEN** its empty `where` node has no predicate children
