## MODIFIED Requirements

### Requirement: Explain action grants and browse available actions from the outline

A tag definition SHALL expose a read-only `actions` field with an expandable entry for each distinct effective action
grant. Each entry SHALL identify its verb, target and declaring tags under `granted-by`. From the selected outline node,
the reader SHALL be able to request the granted actions supported at that revision, with their concrete target paths,
ordered arguments and available constraints. Inspection SHALL leave source unchanged.

#### Scenario: Inspect a Rust function tag

- **WHEN** a reader inspects the `rust.fn` tag
- **THEN** the actions field describes the set grants for `rust.vis-item.visibility` and `rust.fn.return-type`, each
  with its value argument and the respective granting tag, `rust.vis-item` or `rust.fn`, under `granted-by`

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

### Requirement: Enable actions on a concrete instance

An inherited action SHALL expose an `enabled` Boolean on the instance. Its value SHALL be true only when the node has an
applicable grant, its format supports the action on that node and the reader has not disabled it there. The picker,
hosted agent, property editor and direct execution SHALL honor this value. The property viewer SHALL retain disabled
actions for inspection, including the target, granting tags and required arguments of the declaration.

#### Scenario: Disable and re-enable one function’s action

- **WHEN** a reader sets `enabled` to false for `set visibility` on a free function
- **THEN** the setting survives reopening, edits on that function are denied and other functions retain their own
  actions
- **AND** setting it to true again clears the local disable

#### Scenario: A method cannot supply a visibility modifier

- **WHEN** a trait implementation inherits the visibility action from its function type
- **THEN** the action appears disabled on the method and cannot set visibility through any caller
- **AND** the declaration still identifies `rust.vis-item.visibility`, its required value and `rust.vis-item` under
  `granted-by`
