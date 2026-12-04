## ADDED Requirements

### Requirement: Explain declared and available source actions in the property inspector

A tag definition SHALL expose a read-only `actions` field with an expandable entry for each distinct effective action
grant. Each entry SHALL identify its verb, target and declaring tags. From the selected node’s property list, the reader
SHALL be able to request the granted actions supported at that revision, with their concrete target paths, ordered
arguments and available constraints. Inspection SHALL leave source unchanged.

#### Scenario: Inspect a Rust function tag

- **WHEN** a reader inspects the `rust.fn` tag
- **THEN** the actions field describes the set grant for `rust.fn.visibility` and its value argument
- **AND** the `rust.return.declared-type` grant appears on the return tag

#### Scenario: Trace an inherited grant

- **WHEN** a tag inherits a grant through multiple base tags
- **THEN** the inspector lists the action once and identifies each tag that declares it

#### Scenario: Inspect the selected function’s actions

- **WHEN** a reader requests available actions from the property list for a Rust function
- **THEN** the result includes the available visibility and return type actions with their respective node paths,
  arguments and constraints
- **AND** an empty result or discovery failure is visible to the reader
