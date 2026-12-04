## MODIFIED Requirements

### Requirement: Edit a source node’s name or contents

A format MAY grant `set name` or `edit-contents` as a type’s primary edit and declare a single-line or multiline
argument editor. Discovery SHALL require both the type grant and a source range supplied for that node. The host SHALL
apply only the requested text at the granted range in the reviewed revision. It SHALL preserve unrelated nodes and
return the resulting node path after a write.

#### Scenario: Change a Rust parameter name or type

- **WHEN** a function contains `mut count: u32`
- **THEN** its parameter offers `set name` and `set declared-type`
- **AND** changing the name affects only its declaration, including when the function body refers to the old spelling
- **AND** a receiver or destructuring pattern offers no single-identifier name edit

#### Scenario: Replace a written body

- **WHEN** a reader or approved agent submits text for a written function body, including `{}`
- **THEN** the Rust plugin identifies the range between the braces and the host preserves the braces and surrounding
  source
- **AND** the written body may gain or lose nested nodes
- **AND** a bodyless signature offers no body edit

#### Scenario: Change a parameter name from its property

- **WHEN** a reader edits a writable parameter’s `root.name` in the property viewer or an agent submits the same set
  action
- **THEN** the host updates the identifier and returns the resulting node path

## ADDED Requirements

### Requirement: Enable actions on a concrete instance

An inherited action SHALL expose an `enabled` Boolean on the instance. Its value SHALL be true only when the node has an
applicable grant, its format supports the action on that node and the reader has not disabled it there. The picker,
hosted agent, property editor and direct execution SHALL honor this value. The property viewer SHALL retain disabled
actions for inspection.

#### Scenario: Disable and re-enable one function’s action

- **WHEN** a reader sets `enabled` to false for `set visibility` on a free function
- **THEN** the setting survives reopening, edits on that function are denied and other functions retain their own
  actions
- **AND** setting it to true again clears the local disable

#### Scenario: A method cannot supply a visibility modifier

- **WHEN** a trait implementation inherits the visibility action from its function type
- **THEN** the action appears disabled on the method and cannot set visibility through any caller
