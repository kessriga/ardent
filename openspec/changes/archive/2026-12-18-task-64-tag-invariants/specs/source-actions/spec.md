# Spec Delta

## ADDED Requirements

### Requirement: Explain an action's preconditions

For each otherwise eligible action, discovery SHALL explain failed preconditions whose inputs are known. A check waiting
for an argument SHALL remain undecided until that argument is available. Discovery SHALL neither prompt nor execute. No
rule result SHALL grant permission, override an instance restriction or confer provider support.

#### Scenario: Wait for the next period

- **GIVEN** a fixture grants `@task.markDone` and the next period starts on December 18
- **WHEN** a caller inspects the task on December 17
- **THEN** the action is unavailable with the period rule's message and the task remains valid
- **WHEN** the caller runs it on December 18 with the grant still valid
- **THEN** the action succeeds
- **AND** the same date with a revoked grant or a disabled action gives no permission

#### Scenario: Supply the outstanding argument

- **WHEN** a property choice is known but its proposed value is missing
- **THEN** discovery explains any failed receiver-only rule and defers checks that need the value
- **AND** preview with a supplied value checks it against its declared type and preconditions

#### Scenario: Check each placement before offering a move

- **GIVEN** a rule allows a move before one sibling and into one parent
- **WHEN** a caller lists the available moves
- **THEN** Ardent offers those placements and explains why it rejected the others

#### Scenario: Reject creation before asking for initial values

- **WHEN** the requested child type fails a precondition
- **THEN** the child picker omits that choice and direct preview reports the rule without requesting a title

### Requirement: Recheck each action before publication

For preview and execution, Ardent SHALL check the grant, support, restrictions, revision and typed arguments, then the
applicable preconditions on the current target. Before publication it SHALL check invariants on the complete candidate,
including authored values and all affected files. Direct and reviewed requests SHALL use the same checks. A rule failure
SHALL leave no part of the action on disk or pending for recovery.

#### Scenario: Bypass discovery

- **WHEN** a caller submits a direct property edit with a typed value that fails a precondition
- **THEN** Ardent rejects it with the rule, target and message and preserves the source and views

#### Scenario: An input changes without a source revision change

- **GIVEN** the reader reviewed a permitted action
- **WHEN** a stored value or the clock changes before approval and the precondition now fails
- **THEN** Ardent refuses execution without publishing even if the source bytes and arguments still match

#### Scenario: A move crosses the end of its time window

- **GIVEN** Ardent checked the move's preconditions and wrote the first file
- **WHEN** the time window closes before Ardent writes the destination
- **THEN** Ardent finishes the same move, including after an interruption and sync
- **AND** Ardent still checks grants, revisions and conflicts before writing

#### Scenario: Evaluate a moved subtree at its proposed destination

- **WHEN** a move carries stored properties and required children to a new parent
- **THEN** the destination's invariants see those properties and children, and the original parent's invariants see
  their removal

#### Scenario: Check an entire workspace edit

- **WHEN** an approved move would now violate an invariant in one affected file
- **THEN** Ardent names the failing entity and preserves the source and view entries in every file
- **AND** a later sync does not apply the rejected move
