# Spec Delta

## ADDED Requirements

### Requirement: Evaluate a rule on its receiving entity

Project and plugin rules SHALL use the same pure, bounded CEL evaluation and typed effective properties. Both kinds of
rule SHALL be able to read the receiver, its direct children and its descendants. A rule MAY read optional properties.
An invariant SHALL have no access to the clock or action arguments. A precondition SHALL also receive the typed action
arguments and the current date and time from a single host snapshot per check of the action.

#### Scenario: An optional input is absent

- **GIVEN** a one-off task has no frequency
- **WHEN** an invariant guards the comparison with `!has(node.properties.frequency)` using logical OR
- **THEN** the guard permits the missing input without requiring or initializing it
- **AND** an unguarded read of the missing input fails with the rule and target identified

#### Scenario: Read a calculated value on a child

- **WHEN** a rule sums scores on direct children and one score inherits a formula that doubles its local value of 4
- **THEN** that child contributes 8 and a grandchild contributes nothing
- **AND** a rule reading all descendants can include the grandchild

#### Scenario: Use a typed argument and a fresh clock

- **WHEN** a precondition compares an Integer argument to 10 and consults the date while another checks the time
- **THEN** the argument is numeric and both rules see the same instant even across midnight
- **AND** a new execution check reads the clock again
- **AND** declaring an invariant that reads either the clock or the argument fails

### Requirement: Require an affirmative Boolean result

Only Boolean `true` SHALL satisfy a rule. Ardent SHALL reject malformed or effectful expressions at declaration time and
block a write on false, absence, a wrong type, evaluation failure or an exhausted budget. The diagnostic SHALL include
the qualified rule, the target and the declared message, with the cause for invalid results. Evaluation SHALL leave user
data untouched.

#### Scenario: Reject an invalid rule before the first invocation

- **WHEN** a precondition calls an unknown function on `arguments.value` or returns `node.name` as its result
- **THEN** Ardent rejects the declaration even if no action has supplied a value yet

#### Scenario: Distinguish invalid results from a failed condition

- **WHEN** the rule yields `false`, `null`, the String `"true"` or a division error
- **THEN** each check fails and the reader can distinguish the condition, missing result, wrong type and error
- **AND** an ordinary optional property formula returning `null` still leaves the property unset

#### Scenario: Reject effects and bound work

- **WHEN** a rule calls an action operation or exceeds its evaluation limit
- **THEN** Ardent reports the declaration error or limit and invokes no effect
- **AND** independent properties remain available for inspection
