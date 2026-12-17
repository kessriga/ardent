# Spec Delta

## ADDED Requirements

### Requirement: Check the inputs of required formulas at declaration time

When loading or editing a declaration, Ardent SHALL verify that every property a required formula can read is itself
required in the context of that read. The check SHALL follow inherited formulas and transitive dependencies, including
conditional branches. It SHALL cover changes to formulas, requirements and prototype links before saving. An invalid
change SHALL identify the context and dependency path, preserve the prior state and leave optional inputs optional.

#### Scenario: An inherited calculation becomes required

- **GIVEN** `#task.task` declares optional start and due dates and the due date formula reads the start date
- **WHEN** `#task.recurring` requires only the due date
- **THEN** Ardent rejects the declaration and identifies `#task.recurring`, `⁘task.task.due` and `⁘task.task.start`,
  even if every current task has a start date
- **WHEN** the tag requires both dates
- **THEN** the declaration succeeds and the one-off context still permits clearing the start date

#### Scenario: Change a formula or weaken its inputs

- **GIVEN** required `total` reads required `subtotal` which reads required `quantity`
- **WHEN** a reader removes the last requirement for `quantity`, changes a base to lose it or edits `subtotal` to read
  optional `discount` in one branch
- **THEN** the declaration edit fails before publication and the diagnostic traces the affected dependencies
- **AND** no reader has to fill in `discount` to edit the node
- **WHEN** only an optional result reads `discount`
- **THEN** that dependency is permitted

#### Scenario: Distinguish the local input from a dependency

- **WHEN** a required property uses `this.value`, `replace(this)` or `union(this)`
- **THEN** reading its own contribution adds no dependency on another property
- **AND** an effective read that forms a dependency cycle fails validation

#### Scenario: A property read cannot be checked

- **WHEN** the input key depends on runtime data or the declaration cannot guarantee a required property on every
  referenced child
- **THEN** Ardent rejects requiring the result and identifies the unverified read
- **AND** the same expression remains available for an optional result under ordinary formula rules

### Requirement: Report an unsatisfied calculation without substituting a default

Ardent SHALL reject a required formula that is provably always absent. If a valid dependency graph still produces
absence or an evaluation error at runtime, Ardent SHALL preserve the inputs and identify the unsatisfied requirement
separately from any evaluation error. It SHALL NOT substitute a default for a calculated result or ask for an unrelated
optional value.

#### Scenario: Valid inputs do not guarantee a result

- **WHEN** a required calculation returns `null` for one input or divides by zero for another
- **THEN** the Inspector identifies the missing result in both cases and reports an evaluation error only for the
  division
- **AND** other properties remain accessible and no local replacement is written
