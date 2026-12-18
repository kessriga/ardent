# Spec Delta

## ADDED Requirements

### Requirement: Report external invariant violations without changing values

Sync SHALL report each violated invariant on externally changed data with its qualified rule, affected entity and
message. A violation alone SHALL be a warning. Sync SHALL preserve the user's values, keep the affected entity available
for a corrective edit and leave unrelated valid edits available. Sync SHALL NOT treat an unmet action precondition as a
data violation.

#### Scenario: Repair one of two invalid tasks

- **GIVEN** an external edit leaves two active tasks with counts equal to their frequencies
- **WHEN** the reader runs `ardent sync`
- **THEN** it warns about both node paths, exits successfully and preserves both values
- **WHEN** the reader raises one task's frequency above its count and syncs again
- **THEN** that edit succeeds and only the other warning remains

#### Scenario: Delete an invalid task when another task inherits its node path

- **GIVEN** two unchecked tasks violate a rule that reads only their checked state
- **WHEN** the reader deletes the first task and the second takes its node path
- **THEN** the deletion succeeds and sync still reports the surviving task's violation

#### Scenario: Reuse diagnostics only while inputs match

- **WHEN** the reader repeats sync with unchanged inputs
- **THEN** the same warnings appear without rescanning the sources or starting a component for an unchanged check
- **WHEN** a provider value, tag assignment, rule or stored field changes without a source edit
- **THEN** the next sync reports only the violations that still apply, including on nodes without local tag entries

#### Scenario: A task is waiting for its period

- **WHEN** all invariants pass and only the date precondition on `@task.markDone` fails
- **THEN** sync reports no violation and leaves the task unchanged
