# Spec Delta

## MODIFIED Requirements

### Requirement: Check rules against proposed stored values

Ardent SHALL enforce the storage contract and preconditions. It SHALL report failed invariants after publication.

#### Scenario: Clear a required field

- **WHEN** a reader clears a writable value whose provider supports clearing
- **THEN** the value stays clear after reopening and the missing requirement appears on the node

#### Scenario: An individually valid date would reverse the interval

- **GIVEN** a mixin supplies a stored end date and an invariant comparing it with an inherited start date
- **WHEN** the plugin accepts the draft date but it precedes the start
- **THEN** Ardent saves the date and reports the interval invariant on the node

#### Scenario: Reject the first value

- **WHEN** the first proposed stored value on a node fails a set-property precondition
- **THEN** Ardent refuses the write if a precondition fails. An invariant violation alone leaves the new entry in place

