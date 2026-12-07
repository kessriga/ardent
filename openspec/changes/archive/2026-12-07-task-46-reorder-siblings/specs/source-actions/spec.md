# Sibling placement

## ADDED Requirements

### Requirement: Discover and execute a sibling placement

Ardent SHALL offer `move-node` on a granted, enabled source node wherever the active format supports a change of sibling
order. Discovery SHALL identify the selected subtree, its revision, and eligible pairs of direction and sibling node
path. Execution SHALL accept the ordered arguments `before|after` and a distinct sibling node path, and recheck both
targets and the source grant before writing.

#### Scenario: Inspect a move with only one legal direction for a sibling

- **WHEN** a node can move before a particular sibling but cannot move after it
- **THEN** the argument signature declares the directions `before` and `after` and a required sibling node path
- **AND** the sibling argument has no `allowed-values`. The action picker and hosted agent list only the eligible pairs,
  and submitting the unoffered pair fails.

#### Scenario: Move a section directly to the first or last position

- **WHEN** a caller runs
  `ardent action run --revision TOKEN 'guide.md#Guide/Usage' move-node before 'guide.md#Guide/Install'` and Install is
  the first child of Guide
- **THEN** Usage and its descendants precede Install and the caller receives the moved node's resulting path and
  revision
- **AND** placing Usage after the last sibling takes it to the end in one request. The other siblings keep their
  relative order. The current parent needs no receipt or create grant.

#### Scenario: Reject an invalid direct request

- **WHEN** a caller bypasses discovery and submits a stale revision, a revoked or disabled move grant, an unknown
  direction, a self-target, a file root, or a destination under another parent or in another file
- **THEN** Ardent reports the rejected request and preserves the source and saved view data

#### Scenario: Retry sync after a committed action

- **WHEN** the move reaches disk and sync fails
- **THEN** the caller learns that the move committed and can retry sync without moving the node again

## MODIFIED Requirements

### Requirement: Edit a source node’s name or contents

The `node.edit-action` default SHALL select the single-line `@set-property root.name` grant from `#root`. A format MAY
select a granted source property or `set-contents` with a single-line or multiline editor. Discovery SHALL require an
effective grant and a concrete edit offer. The host SHALL apply the requested text only at the granted range in the
reviewed revision, preserve unrelated nodes and return the resulting node path.

#### Scenario: Change a Rust parameter name or type

- **WHEN** a function contains `mut count: u32`
- **THEN** its parameter offers `set-property name` and `set-property declared-type`
- **AND** changing the name affects only its declaration, including when the function body refers to the old spelling
- **AND** a receiver or destructuring pattern offers no single-identifier name edit

#### Scenario: Replace a written body

- **WHEN** a reader or approved agent submits text for a written function body, including `{}`
- **THEN** the Rust plugin identifies the range between the braces and the host preserves the braces and surrounding
  source
- **AND** the written body may gain or lose nested nodes
- **AND** a bodyless signature offers no body edit

#### Scenario: Change a parameter name from its property

- **WHEN** a reader edits a writable parameter’s `root.name` in the property viewer or an agent submits the same
  `set-property` action
- **THEN** the host updates the identifier and returns the resulting node path

#### Scenario: Edit the receiver through the outline or an approved plan

- **WHEN** a reader presses the outline edit key on an editable Rust receiver
- **THEN** the editor opens its current `receiver-form`, and saving applies the same revision-bound `set-property`
  action that an approved agent plan uses
- **AND** disabling that action on the instance also disables its outline shortcut
