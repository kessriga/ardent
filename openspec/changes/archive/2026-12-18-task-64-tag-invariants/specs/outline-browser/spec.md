# Spec Delta

## ADDED Requirements

### Requirement: Inspect effective rules and their owners

The Inspector SHALL distinguish local contributions from effective invariants and action preconditions. Each rule SHALL
show its owner, name, description, formula and message. A reader SHALL be able to follow a rule to its declaring entity
and inspect its base. Inherited rules, plugin declarations and the two union formulas SHALL be read-only.

#### Scenario: Follow an inherited rule

- **WHEN** a node reaches a rule through its base and an assigned tag
- **THEN** the Inspector lists it once and lets the reader open its owner and return to the same selection
- **AND** the reader can inspect `#system.rule` but cannot remove the inherited rule on the node

#### Scenario: Explain an unavailable action

- **WHEN** a granted action is unavailable because its period has not started
- **THEN** the action remains inspectable with the failed rule and message
- **AND** the reader cannot run it or override the failure by toggling `enabled`

### Requirement: Edit local rules in the Inspector

Readers SHALL be able to create, inspect, edit and delete project rules on their writable owners, including new
preconditions on inherited actions. Saving SHALL validate the complete declaration. A changed invariant SHALL hold on
all affected entities. A well-formed precondition SHALL be saveable even when false. Canceling, a stale draft or a
failed check SHALL preserve the previous declarations and values.

#### Scenario: Create and revise an invariant

- **WHEN** a reader appends a local invariant, supplies its name, formula and message and saves
- **THEN** reopening the owner shows the rule and inheritors show its origin
- **WHEN** the reader edits the name, description, message or formula and saves a valid change
- **THEN** all affected Inspectors reflect the revised rule after refresh and reopen

#### Scenario: Strengthen a plugin action locally

- **WHEN** a reader adds a precondition to an inherited action on a project tag and the condition is false today
- **THEN** the valid declaration saves and the Inspector explains why the action is unavailable
- **WHEN** the reader removes that local rule and reopens the project
- **THEN** the original action, grantors and provider checks remain intact

#### Scenario: Refuse unsafe edits

- **WHEN** the reader submits a malformed rule or an invariant that would fail on a descendant in another file
- **THEN** the Inspector identifies the rule and the syntax error or affected entity and leaves the draft correctable
- **AND** canceling the draft preserves the original configuration, views and source

#### Scenario: Another writer changed the rule

- **WHEN** the owner changes after the reader opens a rule for editing or deletion
- **THEN** the Inspector reports a stale draft and preserves the other writer's change
