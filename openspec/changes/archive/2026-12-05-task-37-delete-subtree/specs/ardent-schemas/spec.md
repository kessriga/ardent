## ADDED Requirements

### Requirement: Store a local deletion restriction

A node's anchored `disabled-actions` list SHALL accept the action key `delete-node`. Re-enabling deletion SHALL clear
only that restriction. Existing entries that omit the key SHALL continue to use the inherited grant and the owning
format's support.

Ardent SHALL recognize stored `create TYPE`, `delete` and `edit-contents` restrictions as restrictions on
`create-node TYPE`, `delete-node` and `set-contents` respectively.

#### Scenario: Reopen a node with two restrictions

- **WHEN** a reader disables deletion and a property action on a node, reopens the project and re-enables deletion
- **THEN** the supported delete action becomes available again and the property action remains disabled

#### Scenario: Honor an existing contents restriction

- **WHEN** a node has a stored `disabled-actions` entry for `edit-contents`
- **THEN** discovery omits `set-contents` and direct execution rejects it for that node

## MODIFIED Requirements

### Requirement: Declare permitted source actions on project tags

A project tag definition SHALL accept an optional `actions` list. Each create declaration SHALL be a sequence of the
verb `create-node` and one qualified child type. Each invocation supplies its own type-specific arguments. An omitted
list SHALL contribute no actions.

#### Scenario: Declare permission without fixing the function name

- **WHEN** a project tag in `tag-definitions` contains `actions: [[create-node, rust.fn]]`
- **THEN** the tag grants permission to request creation of a Rust function wherever the Rust plugin supports it

#### Scenario: Reject an invocation stored as a declaration

- **WHEN** a tag contains `actions: [[create-node, rust.fn, reset]]`
- **THEN** Ardent reports the invalid declaration and its owning tag and preserves the authored YAML
