## MODIFIED Requirements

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

## ADDED Requirements

### Requirement: Start a specific choice from the action list

Enter on a group SHALL do nothing, even when the group has one choice. Enter on an enabled choice SHALL start the
existing edit or creation flow for that choice's target and arguments. Disabled choices SHALL remain inspectable. The
action list, direct invocation and hosted execution SHALL enforce the grant, plugin support, local restriction and
reviewed revision for the submitted choice.

#### Scenario: A group has one permitted child type

- **WHEN** an inherent impl permits only `rust.fn` and the reader presses Enter on `create-node`
- **THEN** the selection, folds and source stay as they were
- **WHEN** the reader unfolds the group and presses Enter on `rust.fn`
- **THEN** the creation draft targets that impl with `rust.fn` selected and requests the function name

#### Scenario: Two descendants offer the same property

- **WHEN** the action list offers the same qualified property on two different node paths and the reader starts the
  second choice
- **THEN** the editor opens the second node's value and saving edits only that target

#### Scenario: Reopen with a saved restriction

- **WHEN** a project reopens with a saved restriction on one function's visibility
- **THEN** that choice stays inspectable, Enter cannot start it, and a direct request leaves the source intact
- **AND** the same function can still offer its return type and a sibling can still offer visibility

#### Scenario: Permission changes after the editor opens

- **WHEN** a choice loses permission after selection but before submission
- **THEN** the host rejects the request and preserves the current source bytes
