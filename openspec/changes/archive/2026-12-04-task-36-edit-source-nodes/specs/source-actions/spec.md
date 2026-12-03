## ADDED Requirements

### Requirement: Edit a source node’s name or contents

A format MAY grant `set-name` or `edit-contents` as a type’s primary edit and declare a single-line or multiline
argument editor. Discovery SHALL require both the type grant and a source range supplied for that node. The host SHALL
apply only the requested text at the granted range in the reviewed revision. It SHALL preserve unrelated nodes and
return the resulting node path after a write.

#### Scenario: Change a Rust parameter name or type

- **WHEN** a function contains `mut count: u32`
- **THEN** its parameter offers `set-name` and `set declared-type`
- **AND** changing the name affects only its declaration, including when the function body refers to the old spelling
- **AND** a receiver or destructuring pattern offers no single-identifier name edit

#### Scenario: Replace a written body

- **WHEN** a reader or approved agent submits text for a written function body, including `{}`
- **THEN** the Rust plugin identifies the range between the braces and the host preserves the braces and surrounding
  source
- **AND** the written body may gain or lose nested nodes
- **AND** a bodyless signature offers no body edit
