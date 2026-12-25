# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Store each initialized value as a local field`
- TO: `### Requirement: Store only explicit local values`

## MODIFIED Requirements

### Requirement: Store a declaration on its owner

A tag declaration SHALL use the existing project tag definition or extension. A concrete node's `@tags.yaml` entry SHALL
accept an optional ordered `properties` mapping using the project member declaration grammar. A value for a local
declaration named `name` SHALL use `fields["self.name"]` in that entry. A requirement for that declaration SHALL use the
same key in `requires`. Omitting the field SHALL preserve the declaration. Existing entries without `properties` SHALL
retain their meaning.

#### Scenario: An empty local property survives reopening

- **WHEN** a reader saves the string declaration `review-note` on a function and leaves its value unset
- **THEN** its anchored entry contains `properties: {review-note: string}` or the equivalent detailed declaration
- **AND** reopening the project shows the empty writable row without adding a tag to the function

#### Scenario: A local value shares a name with an inherited value

- **WHEN** the function stores its own priority as 3 and a review priority as 1
- **THEN** one entry can contain `properties: {priority: integer}`, `fields["self.priority"]: 3` and
  `fields["review.priority"]: 1`
- **AND** assigning either value preserves the other, the anchor and unrelated fields

#### Scenario: Extend a project or plugin tag

- **WHEN** a reader adds a property on an eligible tag and reopens the project
- **THEN** its declaration and constraints come from project configuration and appear on nodes carrying that tag
  directly or transitively
- **AND** the installed plugin package and source files retain their original bytes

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

- **WHEN** an edit supplies a duplicate rule identity, an empty message or an unknown action
- **THEN** Ardent names the owner and offending declaration and preserves the previous configuration
- **AND** a project cannot replace a plugin rule by reusing its identity

#### Scenario: Save an invalid project rule for repair

- **WHEN** a reader saves a structurally valid project rule with a malformed formula
- **THEN** the saved rule keeps the formula and the error outline identifies its owner
- **AND** an invalid precondition blocks its action until repaired

#### Scenario: Keep earlier projects unchanged

- **WHEN** a project without rule keys opens, syncs and reopens
- **THEN** the project contributes no rules and Ardent adds no empty keys or per-node copies
- **AND** removing the final local rule leaves inherited rules in force

### Requirement: Store only explicit local values

Adding or removing a requirement SHALL change only the declaration. Ardent SHALL preserve local values and `owned-empty`
markers. Only an explicit value supplied for a node SHALL create a local field on that node.

#### Scenario: Preserve the original value across provider changes

- **WHEN** a reader requires priority on 100 issues with no local priority and a declared default of 5
- **THEN** no issue acquires a local field or a new tag view entry
- **WHEN** a prototype supplies 9 and the project reopens after a cache rebuild
- **THEN** the issues inherit 9

#### Scenario: Edit and restore independently

- **WHEN** one issue saves 3 and another restores an inherited 9
- **THEN** the first owns 3 and the second follows its provider
- **AND** removing the requirement leaves both values intact
- **WHEN** a later node receives the same node path as a removed issue without inheriting its anchor
- **THEN** the later node does not acquire the removed issue's local priority

#### Scenario: Initialize a previously cleared property

- **GIVEN** one issue has explicitly cleared its priority and another inherits a valid priority
- **WHEN** the reader adds a requirement for priority
- **THEN** the first entry keeps its `owned-empty` marker and the issue reports a missing priority
- **AND** the second issue keeps following its provider without a local priority
- **WHEN** the reader then sets the first priority to 4
- **THEN** the first entry owns 4 and its `owned-empty` marker disappears
