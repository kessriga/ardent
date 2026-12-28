# commands Specification

## Purpose

Let callers discover and run commands on a selected node or property while Ardent controls interaction and writes.

## Requirements

### Requirement: Discover and invoke a command on one target

Ardent SHALL offer a common interface for commands supplied by Ardent and enabled plugins. Discovery SHALL return the
applicable qualified command IDs, titles and typed arguments for one target without prompting, executing commands or
changing files. Invocation SHALL bind the command to the original node and, when selected, its qualified property. It
SHALL check applicability and arguments even for direct requests. The caller SHALL receive the completed result, a
cancellation or a diagnostic.

#### Scenario: Select one of two properties with the same short name

- **WHEN** a reader selects `⁘issue.due` on a node that also has `⁘review.due`
- **THEN** discovery uses the selected property's declarations and edit permissions
- **AND** changing the selection while a command waits cannot redirect the edit to the other property

#### Scenario: Supply typed arguments to a property command

- **GIVEN** a provider declares a required Integer argument
- **WHEN** a caller discovers the command
- **THEN** discovery includes the argument name and type without prompting
- **AND** the browser prompts for the argument when the reader runs the command
- **AND** a direct request with missing, extra or invalid arguments fails before the guest runs

#### Scenario: Create a permitted child

- **WHEN** a caller runs `>create rust.fn --name reset` on a Rust impl that permits `rust.fn`
- **THEN** Ardent prepares the existing create-node action and collects any missing construction inputs
- **AND** after confirmation the result identifies the new function by its node path after sync

#### Scenario: Request a denied action directly

- **WHEN** a caller requests creation on an impl that does not grant it or supplies an invalid child type
- **THEN** Ardent reports why the command cannot run and leaves the source and views unchanged

### Requirement: Let a plugin wait for interaction

A plugin command SHALL be able to ask for input, show a result, request confirmation and submit a proposed edit for
review. Ardent SHALL present these interactions and resume the same invocation with the response. Waiting SHALL leave
the terminal responsive and release project locks. Confirmation of a message SHALL confer no edit permission.

#### Scenario: Resume after a prompt

- **WHEN** a test plugin saves a local value and asks for a name
- **THEN** the reader can resize the terminal and another caller can sync the project while the prompt is open
- **AND** submitting a name lets the plugin show the local value and the answer without repeating the prompt or
  restarting

#### Scenario: Cancel a waiting command

- **WHEN** the reader cancels a prompt or declines the proposed edit
- **THEN** Ardent discards the pending edit and reports cancellation
- **AND** a late response cannot commit that edit

### Requirement: Protect each command edit

Ardent SHALL apply the ordinary permissions and validation of each underlying action. When review is required, Ardent
SHALL show the exact candidate, recheck the target, grants and revisions on approval and apply only that candidate. A
plugin SHALL have no direct write access through the command interface.

#### Scenario: Use a modified approval key

- **WHEN** a reader presses Ctrl+Y while a property command awaits confirmation or edit approval
- **THEN** the question stays open and the property stays unchanged

#### Scenario: Reject an obsolete preview

- **WHEN** a caller changes a referenced file or revokes the grant while a rename preview is open
- **THEN** approval reports the stale or denied edit and preserves the current files
- **AND** a replacement candidate requires a new review

#### Scenario: Approve a rename

- **WHEN** the reader approves an unchanged, permitted rename preview
- **THEN** Ardent applies the reviewed declaration and caller edits through the workspace action exactly once
- **AND** the command reports the resulting node path

### Requirement: Enforce rules after command interaction

A command SHALL submit each underlying action for the same checks as a direct request. Ardent SHALL bind the action to
the original target and use the actual action arguments. After a prompt or approval, Ardent SHALL recheck permissions
and preconditions before writing. It SHALL report failed invariants on the resulting entity.

#### Scenario: An action becomes unavailable during a prompt

- **GIVEN** a command asks the reader for a value for a granted action
- **WHEN** another session changes the target's state so the action fails a precondition before the reader answers
- **THEN** the command reports the failed rule on the original target and preserves the other session's change

#### Scenario: A command proposes an invalid property change

- **WHEN** a plugin command returns a value that violates an invariant and the reader approves the proposal
- **THEN** the host saves the value and reports the same invariant failure as a direct edit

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
