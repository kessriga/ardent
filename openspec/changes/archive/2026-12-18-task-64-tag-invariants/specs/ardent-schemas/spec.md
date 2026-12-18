# Spec Delta

## ADDED Requirements

### Requirement: Store rules with their declaring owner

Schema 1 project tag definitions and extensions SHALL accept an optional ordered `invariants` list and an optional
`preconditions` mapping from action ID to ordered rule list. Each item SHALL contain a nonempty local `name`, a
`formula` expression and a nonempty `message`. It MAY include a `description`. Ardent SHALL save only the local
contribution and preserve existing grants, provider declarations and unrelated data.

#### Scenario: Strengthen a plugin action in one project

- **WHEN** a reader adds a check on inherited `@task.markDone` to `#task.recurring` and reopens the project
- **THEN** the project extension for `task.recurring` contains that rule under `preconditions` keyed by `task.markDone`
- **AND** the installed plugin and the `actions` list remain unchanged
- **AND** the inherited check still applies without a copy in the extension

#### Scenario: Reject an invalid declaration

- **WHEN** an edit supplies a duplicate rule identity, an empty message, an invalid formula or an unknown action
- **THEN** Ardent names the owner and offending declaration and preserves the previous configuration
- **AND** a project cannot replace a plugin rule by reusing its identity

#### Scenario: Keep earlier projects unchanged

- **WHEN** a project without rule keys opens, syncs and reopens
- **THEN** the project contributes no rules and Ardent adds no empty keys or per-node copies
- **AND** removing the final local rule leaves inherited rules in force
