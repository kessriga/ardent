## ADDED Requirements

### Requirement: Authorize receipt of an existing subtree

A change of parent SHALL require an enabled source move grant and a destination declaration accepting the source type.
Ardent SHALL resolve both through the base and tags, including transitive contributions and instance restrictions. A
create grant alone SHALL confer no receipt permission. Sibling placement SHALL require no receipt grant.

#### Scenario: Destination grants only creation

- **GIVEN** a tracked file root grants creation of `rust.fn` but does not permit receipt of that type
- **WHEN** a reader searches for a destination or an agent submits that root directly
- **THEN** the picker omits the root and the direct request names the denied destination without writing

#### Scenario: Inspect and revoke inherited receipt

- **WHEN** the parent inherits receipt of the selected type through a tag’s base
- **THEN** the inspector identifies the contributing owner and discovery includes the eligible parent
- **AND** removing the only grant before approval invalidates the move

#### Scenario: Disable the structural grant on a semantic target

- **WHEN** a Rust declaration offers the Move command but its source move permission is disabled
- **THEN** neither the command reference nor a direct semantic action request permits relocation
