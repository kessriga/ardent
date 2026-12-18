# Spec Delta

## ADDED Requirements

### Requirement: Enforce rules after command interaction

A command SHALL submit each underlying action for the same checks as a direct request. Ardent SHALL bind the action to
the original target and use the actual action arguments. Returning from a prompt or approving a review SHALL preserve
the requirement to check current preconditions and proposed invariants before writing.

#### Scenario: An action becomes unavailable during a prompt

- **GIVEN** a command asks the reader for a value for a granted action
- **WHEN** another session changes the target's state so the action fails a precondition before the reader answers
- **THEN** the command reports the failed rule on the original target and preserves the other session's change

#### Scenario: A command proposes an invalid property change

- **WHEN** a plugin command returns a value that violates an invariant and the reader approves the proposal
- **THEN** the host reports the same failure as a direct edit and leaves the property unchanged
