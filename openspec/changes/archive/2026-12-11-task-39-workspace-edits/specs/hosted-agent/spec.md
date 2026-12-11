## ADDED Requirements

### Requirement: Review every replacement in a projected plan

Before approval the host SHALL show every prepared replacement in execution order, grouped within each step by
project-relative file and enclosing node when available. It SHALL show the old and new text and identify line locations
when a file has no outline or no enclosing node. Preview and dismissal SHALL leave the project untouched.

#### Scenario: Inspect two callers on the same line

- **WHEN** a rename changes a declaration in one outline and two calls on the same line of another file without an
  outline
- **THEN** the reader can inspect the declaration under its node path and each call at its own position on that line,
  with the old and new text
- **AND** dismissing the review preserves both files

### Requirement: Prepare dependent actions on the projected workspace

Each step SHALL see all earlier prepared changes and their actual resulting node paths and revisions. The host SHALL
offer the whole plan for approval only when every step can prepare against that projected state. Execution SHALL stop if
a preceding result differs from the one reviewed or an external change invalidates a later step.

#### Scenario: A prior step introduces a caller

- **WHEN** a set step adds a call to `Engine::reset` and the next step renames that method to `restart`
- **THEN** the rename preview includes the new call at its projected location while disk still holds the original source
- **AND** approval applies the set and rename in order, and the resulting call names `restart`

#### Scenario: Address a renamed declaration

- **WHEN** a plan renames a method and then sets a property on the first step's result
- **THEN** the property preview identifies the renamed method by its resulting node path
- **AND** execution uses that same result after the rename succeeds

#### Scenario: A create step references a renamed node in another file

- **WHEN** a later create step requires a reference to a node renamed by an earlier step
- **THEN** its allowed reference values include the projected node path and exclude the obsolete path
- **AND** a child declared by a tag on that node can be referenced under its renamed parent

#### Scenario: A provider can only see the on-disk files

- **WHEN** a dependent action cannot prepare using earlier projected changes
- **THEN** review identifies the step it cannot prepare and leaves the plan unapproved and source intact

#### Scenario: Stop after an external edit between steps

- **WHEN** step one commits and an external edit invalidates step two's prepared rename
- **THEN** the outcome identifies the completed step, the rejected rename and any skipped steps
- **AND** Ardent preserves the first step and the external edit and requires fresh review to continue

#### Scenario: A later structural grant is revoked before approval

- **WHEN** a later create or property edit loses its grant between review and approval
- **THEN** Ardent rejects the plan before publishing the first step
