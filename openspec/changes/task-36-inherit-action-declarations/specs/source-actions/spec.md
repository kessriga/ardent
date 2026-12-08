## MODIFIED Requirements

### Requirement: Set a granted source property

Ardent SHALL accept `set-property <property> <value>` for one source-backed property on one node path. Discovery, action
labels, CLI requests, project grants, saved restrictions and hosted plan verbs SHALL use the spelling `set-property`.
Existing project grants and restrictions using `set` SHALL keep their effect. For each submission it SHALL resolve the
target, recheck current ownership, source revision, grants, plugin support and arguments, and restrict the edit to that
property's source. Success SHALL preserve surrounding bytes, sync and return the affected node path. Source actions
SHALL support incremental edits without requiring a build or type check.

#### Scenario: Direct submission without a grant

- **WHEN** a caller directly submits a `set-property` action for a different property on a node that grants only
  visibility
- **THEN** Ardent rejects the request and all source bytes remain identical

#### Scenario: Selection changed since discovery

- **WHEN** the file revision, grant or format ownership changes after discovery
- **THEN** execution against the old selection rejects the edit and preserves the current source

#### Scenario: Set an absent return type

- **WHEN** a caller sets `return-type` on a function that has no written return annotation
- **THEN** sync reports the written value at the same node path and preserves the function body and surrounding source

### Requirement: Explain action grants and browse available actions from the outline

A tag's read-only `actions` field and the selected node's action list SHALL group properties under `set-property` and
child types under `create-node`. Each verb present SHALL have one foldable action row in the action list. Each choice
SHALL identify its concrete node path, qualified property or child type, declaring tags, ordered arguments, constraints
and availability at the reviewed revision. Inspection SHALL leave source unchanged.

#### Scenario: Inspect a Rust function tag

- **WHEN** a reader inspects the `rust.fn` tag
- **THEN** the actions field describes the property grants for `rust.vis-item.visibility` and `rust.fn.return-type`,
  each with its value argument and the respective granting tag, `rust.vis-item` or `rust.fn`, under `granted-by`

#### Scenario: Trace an inherited grant

- **WHEN** a tag inherits a grant through multiple base tags
- **THEN** the inspector lists the action once and identifies each tag that declares it

#### Scenario: Inspect the selected function’s actions

- **WHEN** a reader requests available actions with the default outline key `a` on a Rust function
- **THEN** the result includes the available visibility and return type actions under one foldable `set-property` row
  with their shared function target and each choice's arguments and constraints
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

- **WHEN** a reader sets `enabled` to false for `set-property visibility` on a free function
- **THEN** the setting survives reopening, edits on that function are denied and other functions retain their own
  actions
- **AND** setting it to true again clears the local disable

#### Scenario: A method cannot supply a visibility modifier

- **WHEN** a trait implementation inherits the visibility action from its function type
- **THEN** the action appears disabled on the method and cannot set visibility through any caller
- **AND** the declaration still identifies `rust.vis-item.visibility`, its required value and `rust.vis-item` under
  `granted-by`

#### Scenario: Preserve disabled actions through an ambiguous move

- **WHEN** a node with a disabled action moves and sync finds several possible destinations
- **THEN** the original candidates keep that restriction across later source edits, further syncs and cache removal
- **AND** after confirmation the chosen node keeps the restriction and the other candidates recover their actions

### Requirement: Edit a source node’s name or contents

The default primary edit SHALL be the single-line `set-property name` action inherited from `#system.root`. A format MAY
choose a granted source property as its primary edit, or choose `edit-contents` with a single-line or multiline editor.
Discovery SHALL require an effective grant and an edit offered for the concrete node. The host SHALL apply only the
requested text at the granted range in the reviewed revision, preserve unrelated nodes and return the resulting node
path.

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

- **WHEN** a reader edits a writable parameter’s `system.root.name` in the property viewer or an agent submits the same
  `set-property` action
- **THEN** the host updates the identifier and returns the resulting node path

#### Scenario: Edit the receiver through the outline or an approved plan

- **WHEN** a reader presses the outline edit key on an editable Rust receiver
- **THEN** the editor opens its current `receiver-form`, and saving applies the same revision-bound `set-property`
  action that an approved agent plan uses
- **AND** disabling that action on the instance also disables its outline shortcut
