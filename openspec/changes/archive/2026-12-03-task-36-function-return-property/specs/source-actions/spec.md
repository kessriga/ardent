## MODIFIED Requirements

### Requirement: Set a granted source property

Ardent SHALL accept `set <property> <value>` for one source-backed property on one node path. For each submission it
SHALL resolve the target, recheck current ownership, source revision, grants, plugin support and arguments, and restrict
the edit to that property's source. Success SHALL preserve surrounding bytes, sync and return the affected node path.
Source actions SHALL support incremental edits without requiring a build or type check.

#### Scenario: Direct submission without a grant

- **WHEN** a caller directly submits a set action for a different property on a node that grants only visibility
- **THEN** Ardent rejects the request and all source bytes remain identical

#### Scenario: Selection changed since discovery

- **WHEN** the file revision, grant or format ownership changes after discovery
- **THEN** execution against the old selection rejects the edit and preserves the current source

#### Scenario: Set an absent return type

- **WHEN** a caller sets `return-type` on a function that has no written return annotation
- **THEN** sync reports the written value at the same node path and preserves the function body and surrounding source

### Requirement: Explain action grants and browse available actions from the outline

A tag definition SHALL expose a read-only `actions` field with an expandable entry for each distinct effective action
grant. Each entry SHALL identify its verb, target and declaring tags under `granted-by`. From the selected outline node,
the reader SHALL be able to request the granted actions supported at that revision, with their concrete target paths,
ordered arguments and available constraints. Inspection SHALL leave source unchanged.

#### Scenario: Inspect a Rust function tag

- **WHEN** a reader inspects the `rust.fn` tag
- **THEN** the actions field describes the set grants for `rust.fn.visibility` and `rust.fn.return-type`, each with its
  value argument and `rust.fn` under `granted-by`

#### Scenario: Trace an inherited grant

- **WHEN** a tag inherits a grant through multiple base tags
- **THEN** the inspector lists the action once and identifies each tag that declares it

#### Scenario: Inspect the selected function’s actions

- **WHEN** a reader requests available actions with the default outline key `a` on a Rust function
- **THEN** the result includes the available visibility and return type actions as distinct, foldable entries with their
  shared function target and each action's arguments and constraints
- **AND** an empty result or discovery failure is visible to the reader

#### Scenario: Browse several actions

- **WHEN** a reader opens the available actions on a node
- **THEN** the centered window uses three quarters of the usual project dialog width, identifies the selected node in
  its title and starts the list on the first action
- **AND** descendant targets use relative paths, and actions start folded
- **AND** the reader can move with Up/Down or `k`/`j`, unfold with Right or `l`, fold with Left or `h`, and return to
  the same outline node with `q` or Esc
- **AND** the list follows the configured property navigation bindings and shows their primary keys when hints are
  enabled. The default footer reads `jk move · hl fold · q/Esc close`
- **AND** the reader can show or hide hints with the shared navigation hint key. The title and content have a one-cell
  horizontal inset. When the path exceeds the title width, the visible suffix identifies the selected node

#### Scenario: Dismiss discovery

- **WHEN** the action window is loading, has no available actions or shows a discovery error
- **THEN** the title still identifies the selected node, and pressing `q` closes the window and returns to the outline
