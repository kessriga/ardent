# source-actions Specification

## Purpose
Let a caller discover the edits a source node permits and submit a complete request without a terminal or a prompt.

## Requirements

### Requirement: Discover and invoke actions without interaction

Ardent SHALL expose discovery and invocation for a target node path without requiring an interactive terminal. Discovery
SHALL identify the permitted verb, child type and ordered argument names required by the format plugin. A create request
SHALL carry the child type first, followed by the arguments for that type. Missing or invalid arguments SHALL return an
error to the caller.

#### Scenario: An agent creates a named function

- **WHEN** a caller lists actions for an inherent Rust impl and submits the advertised `create rust.fn reset` request
  for its node path with standard input closed
- **THEN** the request succeeds without reading input and sync shows a direct child labeled `fn reset`

#### Scenario: An incomplete request cannot start an edit

- **WHEN** a caller submits `create rust.fn` to an eligible node
- **THEN** the request fails with a diagnostic identifying the missing name and the source bytes stay identical

### Requirement: Check the target before committing an insertion

Ardent SHALL check permission, plugin support, parent identity and source revision at execution. It SHALL restrict a
successful write to one insertion in the selected tracked source file. It SHALL reject an invalid insertion, stale
selection or changed permission before writing. Success SHALL preserve all pre-existing source bytes and refresh the
outline through sync.

#### Scenario: The file changes after the reader selects an action

- **WHEN** an external edit changes the selected source before the reader submits the request
- **THEN** Ardent reports a stale selection and preserves the external edit byte for byte

#### Scenario: A caller bypasses discovery

- **WHEN** a caller directly requests creation on a node that does not permit the action
- **THEN** the request fails and leaves the source bytes identical

#### Scenario: The plugin proposes an insertion in the wrong block

- **WHEN** a proposed insertion falls outside the selected parent or the resulting scan puts the new node under a
  sibling
- **THEN** the host rejects the insertion before writing the file

### Requirement: Describe complete action signatures

For each granted action supported by the active format plugin, read-only discovery SHALL give the outline and agent the
same verb and ordered parameters, including each name, type, required status and applicable value constraints. Discovery
SHALL bind the target to a source revision. Creating a Rust function SHALL keep the existing child-type-first
invocation.

#### Scenario: Inspect a create signature

- **WHEN** either caller asks what it can do at the same eligible impl and revision
- **THEN** it can identify the verb `create`, required child type `rust.fn`, and required text argument `name` with the
  Rust identifier and local name constraints
- **AND** inspecting the signature leaves source and authored project data unchanged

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

### Requirement: Edit a source node’s name or contents

A format MAY grant `set name` or `edit-contents` as a type’s primary edit and declare a single-line or multiline
argument editor. Discovery SHALL require both the type grant and a source range supplied for that node. The host SHALL
apply only the requested text at the granted range in the reviewed revision. It SHALL preserve unrelated nodes and
return the resulting node path after a write.

#### Scenario: Change a Rust parameter name or type

- **WHEN** a function contains `mut count: u32`
- **THEN** its parameter offers `set name` and `set declared-type`
- **AND** changing the name affects only its declaration, including when the function body refers to the old spelling
- **AND** a receiver or destructuring pattern offers no single-identifier name edit

#### Scenario: Replace a written body

- **WHEN** a reader or approved agent submits text for a written function body, including `{}`
- **THEN** the Rust plugin identifies the range between the braces and the host preserves the braces and surrounding
  source
- **AND** the written body may gain or lose nested nodes
- **AND** a bodyless signature offers no body edit

#### Scenario: Change a parameter name from its property

- **WHEN** a reader edits a writable parameter’s `root.name` in the property viewer or an agent submits the same set
  action
- **THEN** the host updates the identifier and returns the resulting node path

### Requirement: Enable actions on a concrete instance

An inherited action SHALL expose an `enabled` Boolean on the instance. Its value SHALL be true only when the node has an
applicable grant, its format supports the action on that node and the reader has not disabled it there. The picker,
hosted agent, property editor and direct execution SHALL honor this value. The property viewer SHALL retain disabled
actions for inspection.

#### Scenario: Disable and re-enable one function’s action

- **WHEN** a reader sets `enabled` to false for `set visibility` on a free function
- **THEN** the setting survives reopening, edits on that function are denied and other functions retain their own
  actions
- **AND** setting it to true again clears the local disable

#### Scenario: A method cannot supply a visibility modifier

- **WHEN** a trait implementation inherits the visibility action from its function type
- **THEN** the action appears disabled on the method and cannot set visibility through any caller
