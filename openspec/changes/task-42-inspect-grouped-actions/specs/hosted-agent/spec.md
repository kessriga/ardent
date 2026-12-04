## ADDED Requirements

### Requirement: Discover and submit a specific action choice

Hosted discovery SHALL return `allowed-properties` and `allowed-types` as structured lists for the corresponding
actions. Each choice SHALL identify its declaration, granting tags, enabled state, node path, ordered parameters and
applicable constraints for the reviewed revision. A plan SHALL identify the concrete choice and supply its required
arguments. Only a permitted choice can execute after approval.

#### Scenario: Create a function and set its return type

- **WHEN** the agent inspects an eligible impl
- **THEN** the `rust.fn` choice advertises the child type first, followed by the required name and its identifier
  constraint
- **WHEN** the reader approves a valid plan that submits `create-node` with `["rust.fn", "reset"]` and `set-property`
  with `["return-type", "u32"]` on the first step's result
- **THEN** the host applies those exact requests in order and sync shows the new function's return type

#### Scenario: Only one of two choices is enabled

- **WHEN** the agent inspects a function with a local restriction on visibility
- **THEN** it can distinguish the disabled visibility choice from an enabled return type choice in the structured list
- **AND** the host refuses a request to set visibility, including one submitted without discovery or disabled after
  review

#### Scenario: Discover subtree deletion

- **WHEN** the agent discovers `delete-node` on an eligible node
- **THEN** its description states that deletion removes the selected node and all its descendants from the source file
- **AND** the action has an empty parameter list and no separate `scope` field
