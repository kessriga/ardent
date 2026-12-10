## ADDED Requirements

### Requirement: Declare Rust semantic rename

The Rust format package SHALL declare `rust-analyzer` as its default server and `rust.rename` as its semantic rename
action. The command SHALL inherit its identifier target and required string argument `new-name` from `lsp.rename`. For
an eligible method, the package SHALL identify the declaration’s name in the selected source revision. Existing
structural name edits SHALL keep their local behavior.

#### Scenario: Select a method with attributes

- **WHEN** a reader selects a granted method whose declaration starts with a documentation comment, an attribute and
  `pub fn`
- **THEN** semantic rename targets the method identifier in that revision, even if its name also occurs in the comment
- **AND** the request carries the new name supplied by the caller

#### Scenario: Browse Rust without a server

- **WHEN** the server is disabled or unavailable
- **THEN** the Rust outline still opens and a permitted structural property edit can still change the declaration
