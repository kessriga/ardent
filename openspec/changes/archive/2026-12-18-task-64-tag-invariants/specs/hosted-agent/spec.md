# Spec Delta

## ADDED Requirements

### Requirement: Apply rules to each step of a hosted plan

The agent SHALL receive the same availability and rule diagnostics as the terminal for the same target and inputs. Each
step SHALL satisfy preconditions against the state left by earlier steps and invariants on its own complete result.
Ardent SHALL check the projected steps before review, repeat the checks after approval and recheck each action on
current inputs at execution.

#### Scenario: An invalid step precedes its intended repair

- **WHEN** a plan first lowers the frequency of an active task to its count and then proposes to reset the count
- **THEN** the first step fails review with its rule and node path and neither edit reaches disk

#### Scenario: A preceding edit changes availability

- **WHEN** the first step changes a property needed by the second step's precondition
- **THEN** preview of the second step sees the proposed value and explains any resulting failure
- **AND** preview leaves source, configuration and views unchanged

#### Scenario: A rename or move changes a reference

- **WHEN** an earlier step rewrites a reference in the project configuration or a separate file's view
- **THEN** later steps check the proposed reference and source text together
- **AND** if a rule fails during review, the original files, configuration and views remain unchanged

#### Scenario: An approved plan becomes stale

- **WHEN** a rule blocks an approved step during the checks before the first write
- **THEN** the agent receives the step number, target and reason and no step commits
- **WHEN** an external change instead blocks the next step after an earlier action committed
- **THEN** the host reports the completed action, rejects the affected step and skips later steps
