# Spec Delta

## ADDED Requirements

### Requirement: Verify related subtrees in one semantic move

A format plugin MAY propose additional subtree moves required by the selected declaration. The host SHALL independently
check the complete set of sources, destinations, insertion boundaries and permitted repairs against the same workspace.
It SHALL limit semantic queries to verified source subtrees and reject any mismatch before approval. A component without
this capability SHALL retain its existing operations.

#### Scenario: Omit or substitute an implementation

- **GIVEN** two implementations supply explicit definitions of the selected member
- **WHEN** a provider omits one, duplicates one or substitutes an unrelated definition with the same name
- **THEN** the host rejects the proposal before review and preserves all files

#### Scenario: Change a qualifier without changing the member name

- **WHEN** the provider proposes replacing `Engine` with `Control` in `<Motor as Engine>::reset`
- **THEN** the host permits the repair only for a verified use of the moved member that reaches its matching definition
- **AND** an edit to a qualifier on an unrelated use or a query outside the verified subtrees blocks approval

#### Scenario: Load a component without support for related moves

- **WHEN** the installed component supports single declaration moves only
- **THEN** the outline and agent retain those moves, omit trait member moves and reject direct requests for them
