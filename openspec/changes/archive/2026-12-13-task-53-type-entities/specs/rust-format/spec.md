## MODIFIED Requirements

### Requirement: Declare Rust semantic rename

The Rust format package SHALL declare `rust-analyzer` as its default server and `rust.rename` as its semantic rename
action. The base of `rust.rename` SHALL be `lsp.rename`, whose base SHALL be `system.action`. The command SHALL inherit
its identifier target and required string argument `new-name` from `lsp.rename`. The package SHALL grant rename on named
declarations and provide the identifier range in the selected source revision. Existing structural name edits SHALL keep
their local behavior.

#### Scenario: Inspect the rename declaration

- **WHEN** a reader inspects Rust rename in Commands
- **THEN** `system.action.granted-by` shows the granting node types and `system.action.arguments` lists `new-name`
- **AND** the `new-name` argument declares the required string supplied at invocation and appears once under `arguments`

#### Scenario: Select a method with attributes

- **WHEN** a reader selects a granted method whose declaration starts with a documentation comment, an attribute and
  `pub fn`
- **THEN** semantic rename targets the method identifier in that revision, even if its name also occurs in the comment
- **AND** the request carries the new name supplied by the caller

#### Scenario: Rename a module or another named declaration

- **WHEN** the selected node is a module, function, trait, struct, union, enum, variant, field, type alias, constant,
  static, macro, named generic or named parameter
- **THEN** the Rust plugin grants rename when the node exposes a single editable identifier
- **AND** an unnamed node or receiver supplies no rename target

#### Scenario: Preserve the other name in record shorthand

- **WHEN** a field and a local binding share a shorthand occurrence such as `Gauge { value }`
- **THEN** renaming the field to `reading` previews `Gauge { reading: value }`
- **AND** renaming the binding to `reading` instead previews `Gauge { value: reading }`

#### Scenario: Preserve the parameter binding after a rename

- **WHEN** a proposed name would bind an edited use to another local, or a local macro may capture a parameter that the
  server omitted
- **THEN** Ardent rejects the rename before approval and preserves the original binding

#### Scenario: Equivalent spellings in a trait and its implementation

- **WHEN** a trait declares `r#tick` and an implementation declares `tick`
- **THEN** the reader can rename the method and review its resolved callers from either declaration

#### Scenario: Browse Rust without a server

- **WHEN** the server is disabled or unavailable
- **THEN** the Rust outline still opens and a permitted structural property edit can still change the declaration
