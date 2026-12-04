## ADDED Requirements

### Requirement: Discover and execute a subtree deletion

Discovery for an eligible target SHALL identify the node path, revision, verb `delete-node`, empty parameter list and
scope of the selected node and all its descendants. Execution SHALL accept zero arguments, including through the
noninteractive CLI, and recheck the tracked target, revision, effective grant, local restriction and format ownership
and support before writing.

#### Scenario: Submit the advertised command

- **WHEN** a caller uses `action list` on an eligible node and runs the advertised delete action against the reviewed
  revision with standard input closed
- **THEN** the command completes without a prompt and returns the surviving parent's node path after sync

#### Scenario: Reject an ineligible request

- **WHEN** a caller targets a file root, a source-free node, or a stale, disabled or unsupported target, bypasses
  discovery after a permission or ownership change, or supplies an extra argument
- **THEN** Ardent reports the rejection and preserves the current source bytes

### Requirement: Verify removal before publishing

Before replacing the source file, Ardent SHALL rescan the candidate and verify that it removes exactly the selected
subtree. It SHALL preserve unrelated bytes, surviving nodes, their order and parentage, allowing positional node paths
to change. Rejection SHALL leave the file intact. After publication, a sync failure SHALL report that deletion committed
and allow sync to be retried without another deletion.

#### Scenario: Duplicate labels renumber

- **WHEN** a reader deletes the first of two sibling Markdown sections named Install
- **THEN** the second section survives with its original bytes under the same parent and its node path loses its
  positional suffix

#### Scenario: A candidate damages the outline

- **WHEN** a proposed deletion produces a scan error, removes another node, or gives a surviving node a different parent
- **THEN** Ardent rejects the candidate before writing

#### Scenario: Sync fails after the source write

- **WHEN** the file replacement succeeds and sync fails
- **THEN** the caller sees a committed deletion with a sync error and can retry sync without deleting another subtree

## MODIFIED Requirements

### Requirement: Edit a source node’s name or contents

The default primary edit SHALL be the single-line `set-property name` action inherited from `#root`. A format MAY choose
a granted source property as its primary edit, or choose `set-contents` with a single-line or multiline editor.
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

- **WHEN** a reader edits a writable parameter’s `root.name` in the property viewer or an agent submits the same
  `set-property` action
- **THEN** the host updates the identifier and returns the resulting node path

#### Scenario: Edit the receiver through the outline or an approved plan

- **WHEN** a reader presses the outline edit key on an editable Rust receiver
- **THEN** the editor opens its current `receiver-form`, and saving applies the same revision-bound `set-property`
  action that an approved agent plan uses
- **AND** disabling that action on the instance also disables its outline shortcut

#### Scenario: Honor an existing contents restriction

- **WHEN** a node has a stored `disabled-actions` entry for `edit-contents`
- **THEN** discovery omits `set-contents` and direct execution rejects it for that node

### Requirement: Discover and invoke actions without interaction

Ardent SHALL expose discovery and invocation for a target node path without requiring an interactive terminal. Discovery
SHALL identify the permitted verb, child type and ordered argument names required by the format plugin. A create request
SHALL carry the child type first, followed by the arguments for that type. Missing or invalid arguments SHALL return an
error to the caller. The CLI SHALL advertise `create-node`, `delete-node` and `set-contents` and accept their earlier
names `create`, `delete` and `edit-contents` as aliases.

#### Scenario: An agent creates a named function

- **WHEN** a caller lists actions for an inherent Rust impl and submits the advertised `create-node rust.fn reset`
  request for its node path with standard input closed
- **THEN** the request succeeds without reading input and sync shows a direct child labeled `fn reset`

#### Scenario: An incomplete request cannot start an edit

- **WHEN** a caller submits `create-node rust.fn` to an eligible node
- **THEN** the request fails with a diagnostic identifying the missing name and the source bytes stay identical

### Requirement: Describe complete action signatures

For each granted action supported by the active format plugin, read-only discovery SHALL give the outline and agent the
same verb and ordered parameters, including each name, type, required status and applicable value constraints. Discovery
SHALL bind the target to a source revision. Creating a Rust function SHALL keep the existing child-type-first
invocation.

#### Scenario: Inspect a create signature

- **WHEN** either caller asks what it can do at the same eligible impl and revision
- **THEN** it can identify the verb `create-node`, required child type `rust.fn`, and required text argument `name` with
  the Rust identifier and local name constraints
- **AND** inspecting the signature leaves source and authored project data unchanged
