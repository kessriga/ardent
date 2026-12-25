# Spec Delta

## MODIFIED Requirements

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
