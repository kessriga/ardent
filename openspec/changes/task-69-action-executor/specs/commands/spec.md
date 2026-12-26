## ADDED Requirements

### Requirement: Check the current entities a command would change

Before a command runs an action, Ardent SHALL check its target and each existing entity whose authored state the action
would change, including owners of rewritten references. An unsatisfied requirement, invalid stored value, failed
calculation or invariant violation on any of them SHALL block the command. Ardent SHALL name the entity and cause. It
SHALL repeat the check after interaction and immediately before writing.

#### Scenario: The target already has an error

- **GIVEN** a heading lacks a required value or has a failed optional calculation
- **WHEN** the reader lists applicable commands on that heading
- **THEN** the command that would edit it is unavailable
- **WHEN** a caller requests that command directly
- **THEN** Ardent refuses the command and identifies the heading and property
- **AND** the Inspector still allows direct edits to its writable properties

#### Scenario: A reference owner becomes invalid during review

- **GIVEN** a command would rename a valid heading and rewrite a stored reference on `other.md#Index`
- **WHEN** a calculation on `other.md#Index` fails before publication because a read-only input changes
- **THEN** Ardent reports the failure on `other.md#Index` and leaves the heading, view entries and configuration intact

#### Scenario: An invalid declaration owner would change

- **GIVEN** a tag with a failed invariant declares a reference to a valid heading
- **WHEN** the command would rewrite that reference in the project configuration
- **THEN** Ardent identifies the tag and invariant and refuses the command before changing any file

#### Scenario: A command reads an entity with an independent error

- **GIVEN** a precondition reads a valid priority from another node with an unrelated invariant violation
- **WHEN** the rule passes and the command changes only valid entities
- **THEN** the command can run and the other node retains its diagnostic
- **AND** an error on an untouched entry in the same file also leaves the command available

#### Scenario: A permitted command introduces an error

- **GIVEN** all entities the command will change are valid and all preconditions pass
- **WHEN** the resulting name causes a calculation to fail or an invariant to become false
- **THEN** Ardent saves the rename and reports the error on the resulting entity
- **AND** the reader can repair the error through direct editing

### Requirement: Keep direct property editing available for repair

An existing error SHALL leave every otherwise writable property and formula available for direct editing, with or
without preview. Ardent SHALL still verify the target's identity, grant, provider support, instance restrictions, input
type, revisions and explicit preconditions. It SHALL report remaining errors after saving.

#### Scenario: Repair either input to an invariant

- **GIVEN** the values of `count` and `frequency` each meet their type constraints but violate `count < frequency`
- **WHEN** the reader selects either property in the Inspector
- **THEN** the reader can edit it even if the change leaves the invariant unsatisfied
- **AND** the diagnostic clears once the values satisfy the invariant

#### Scenario: Fix a calculation through a reviewed name edit

- **GIVEN** a calculation fails because the heading name has three characters
- **WHEN** the reader previews and approves a direct edit of `system.root.name` from `New` to `Good`
- **THEN** Ardent saves the new name and clears the repaired calculation error even if another error remains

#### Scenario: The repair itself fails a precondition

- **WHEN** the reader directly edits a writable property on an invalid entity and the proposed value fails an explicit
  precondition
- **THEN** Ardent reports the failed precondition and preserves the original value
