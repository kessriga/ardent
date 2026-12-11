## MODIFIED Requirements

### Requirement: Declare permitted source actions on project tags

A project tag definition SHALL accept an optional `actions` list. Each create declaration SHALL be a sequence of the
verb `create-node` and one qualified child type. Each workspace declaration SHALL be a sequence of `workspace` and one
qualified plugin action ID. Each invocation supplies its own arguments. An omitted list SHALL contribute no actions. The
anchored `disabled-actions` list on a node MAY disable a granted workspace action by its qualified ID.

#### Scenario: Declare permission without fixing the function name

- **WHEN** a project tag in `tag-definitions` contains `actions: [[create-node, rust.fn]]`
- **THEN** the tag grants permission to request creation of a Rust function wherever the Rust plugin supports it

#### Scenario: Reject an invocation stored as a declaration

- **WHEN** a tag contains `actions: [[create-node, rust.fn, reset]]`
- **THEN** Ardent reports the invalid declaration and its owning tag and preserves the authored YAML

#### Scenario: Disable a granted workspace action on one node

- **WHEN** a node inherits `actions: [[workspace, rust.rename]]` from an owner and stores
  `disabled-actions: [rust.rename]` on its own entry
- **THEN** the node cannot run that action until it is enabled again
