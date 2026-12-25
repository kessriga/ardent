# source-actions Specification

## Purpose
Let a caller discover the edits a source node permits and submit a complete request without a terminal or a prompt.

## Requirements

### Requirement: Discover and invoke actions without interaction

Callers SHALL be able to list and run actions on a node path without a terminal. Discovery SHALL list permitted verbs,
arguments and selector values. Only the child type is positional for creation. The CLI and command bar SHALL accept
`--property value` and `--property=value` in any order. Format input names select their declared bindings. Other flags
select stored properties by short or qualified name, optionally prefixed by a relative node path and `/`.

#### Scenario: Complete and run a flag with an escaped separator

- **WHEN** a caller types a flag whose node path contains `\=`
- **THEN** completion and execution treat the escaped equals sign as part of the node path
- **AND** both use the first unescaped `=` to start the value

#### Scenario: Address a child whose name contains an equals sign

- **GIVEN** the new node has a String property `review.note` and a child named `note=ops`
- **WHEN** the caller previews `--note\=ops/system.root.show-when-empty=true --note=a=b/c`
- **THEN** the preview sets `system.root.show-when-empty` on the child and `review.note` to `a=b/c` on the new node
- **AND** the caller can apply the same approval with `--note\=ops/system.root.show-when-empty true --note=a=b/c`

#### Scenario: Use an earlier action spelling

- **WHEN** the CLI advertises `create-node` and `delete-node`
- **THEN** it also accepts `create` and `delete` for these operations
- **AND** callers edit contents through `set-property system.node.content` and Ardent rejects retired content verbs

#### Scenario: An agent creates a named function

- **WHEN** a caller lists actions for an inherent Rust impl and submits the `create-node rust.fn --name reset` request
  for its node path with standard input closed
- **THEN** the request succeeds without reading input and sync shows a direct child labeled `fn reset`

#### Scenario: An incomplete request cannot start an edit

- **WHEN** a caller submits `create-node rust.fn` to an eligible node
- **THEN** the request fails with a diagnostic identifying the missing name and the source bytes stay identical

#### Scenario: Reject trailing positional creation values

- **WHEN** a caller passes a bare value after the child type
- **THEN** the caller receives a diagnostic requesting a named flag and the source stays unchanged

#### Scenario: Use a property named help

- **WHEN** the caller passes `--help` before the child type
- **THEN** the CLI prints usage
- **WHEN** the caller passes `--help docs` or `--help=docs` anywhere after the child type
- **THEN** the CLI treats it as an assignment to `help`

#### Scenario: Reject a role used as a path to a format input

- **WHEN** a caller passes `--first-field/system.root.name count` to create a union
- **THEN** the CLI and command bar direct the caller to `--field-name count`

#### Scenario: Reorder equivalent flags

- **GIVEN** a struct field has one writable `count` property
- **WHEN** the caller previews `create-node rust.field --name items --declared-type u32 --count 32`
- **THEN** the same values in another flag order produce the same approval digest
- **AND** changing the count invalidates the approval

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
- **THEN** it can identify the verb `create-node`, required `child-type` selector and permitted value `rust.fn`
- **AND** previewing that choice requests `system.root.name` on the new function with the Rust identifier and local name
  constraints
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

- **WHEN** a reader requests available actions with the default outline key `A` on a Rust function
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

### Requirement: Edit a source node’s name or contents

The default `system.node.edit-action` SHALL select the single-line `@set-property system.root.name` grant from
`#system.root`. A format MAY select a granted source property and a single-line or multiline editor. Discovery SHALL
require an effective grant and a concrete edit offer. The host SHALL use the plugin to encode the value at the granted
range in the reviewed revision, preserve unrelated nodes and return the resulting node path.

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

### Requirement: Show the effective outline edit action

Each source node’s `system.node.edit-action` SHALL contain the inherited primary action only if that instance offers the
action and it is enabled. Otherwise the property SHALL be empty. The outline edit key and its hint SHALL use this
resolved property. Inspecting the type tag SHALL show its declared default.

#### Scenario: Inspect the outline edit on a YAML scalar and its parent

- **WHEN** a YAML mapping in a sequence contains a written scalar named `port`
- **THEN** the scalar’s `edit-action` reads `@set-property system.node.content` and the outline edit key opens that
  value
- **AND** the mapping’s `edit-action` is empty and the outline edit key leaves it selected
- **WHEN** the reader disables the scalar’s content edit
- **THEN** its `edit-action` becomes empty and the outline edit key leaves it selected

#### Scenario: Inspect a Markdown item with editable properties

- **WHEN** a checkbox has an editable `checked` property and a stored deadline supplied by the Markdown task view
- **THEN** its `edit-action` is empty and each property can still be edited in the property viewer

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

### Requirement: Resolve the same creation and property choices for both callers

For the same node path and revision the picker and hosted agent SHALL expose the same concrete choices, grant sources,
availability, action arguments and initialization requirements. Child creation SHALL require an effective grant on the
parent's type or assigned tags and a format offer at the insertion point. Execution SHALL recheck selector membership,
restrictions, arguments and supplied property values before publishing.

#### Scenario: Select a child type before entering values

- **WHEN** a caller supplies the `rust.field` selector on a struct with a written braced field list
- **THEN** the action has all its arguments, and preview requests `system.root.name` and `rust.field.declared-type` on
  the field

#### Scenario: A grant has no executable offer

- **WHEN** a tag grants a child type but the selected parent has no supported insertion point, or the reader has
  disabled creation of that type there
- **THEN** inspection can explain the grant and its availability, the picker cannot submit it, and a caller supplying
  the tag directly receives a rejection with the source intact

#### Scenario: Restrict a new source action

- **WHEN** an action is disabled on the selected node after discovery, or an edit is submitted against stale source
- **THEN** direct execution and the approved agent step both reject that request and preserve the current source bytes

### Requirement: Preview an action and resolve outstanding properties

Given an action, target, revision and declared arguments, preview SHALL return outstanding properties or a complete,
verified candidate. Callers SHALL be able to supply a subset and preview again. Preview and cancellation SHALL preserve
source, structure, views and configuration. Execution SHALL recheck revision, grants, restrictions and candidate
validity before publishing a complete request.

#### Scenario: Describe an outstanding property to a caller

- **WHEN** preview needs a value for a prospective node
- **THEN** the entry identifies its draft owner, qualified property, value type, display order, description and any
  constraints or allowed values
- **AND** a valid suggested default appears separately from supplied initialization values

#### Scenario: Fill in two names during union creation

- **WHEN** preview receives the union's name and its required first field still lacks a name and a type
- **THEN** it requests only the first field's `system.root.name` and `rust.field.declared-type`
- **WHEN** the caller supplies both for that owner
- **THEN** preview returns the verified candidate with the union's original name and writes nothing

#### Scenario: Reject a mismatched initialization value

- **WHEN** a submitted value refers to a different preview, owner or declaration, violates its type or allowed values,
  or the source revision has changed
- **THEN** the host rejects the request and leaves the project untouched

#### Scenario: Preview an action that needs no initialization

- **WHEN** a caller previews an enabled property edit with a valid selector and value at the current revision
- **THEN** the same interface returns a verified candidate ready for approval without requesting more values

### Requirement: Verify the structural effect of a create or property edit

Before publishing, the host SHALL rescan candidate bytes, verify the requested direct child or property value, and
preserve the unrelated outline and bytes. After success it SHALL return the resulting node path and revision for later
edits.

#### Scenario: An insertion absorbs existing Markdown content

- **WHEN** a proposed insertion introduces the requested heading but moves an existing sibling beneath it
- **THEN** the host rejects it before writing the file

#### Scenario: A plugin changes more than a checkbox marker

- **WHEN** a checkbox replacement produces the requested Boolean but also replaces part of the item's text
- **THEN** the host rejects the replacement and the original bytes stay intact

### Requirement: Publish supplied properties with the created node

Ardent SHALL publish explicit, valid stored inputs atomically with the new node. It SHALL allow omitted domain values.
For each prepared assignment, the CLI preview and terminal review SHALL show the full node path, qualified property name
and value to be stored.

#### Scenario: Review an explicit stored value

- **GIVEN** a new field named `items` has one writable property named `priority`
- **WHEN** the reader previews creation with `--priority 3`
- **THEN** the CLI preview notes and terminal review identify the field's node path, `review.priority` and the integer
  `3`
- **AND** omitting the flag leaves the assignment out of the review and the saved view

#### Scenario: A Rust field requires a review priority

- **WHEN** a project requires an integer `review.priority` on each Rust field and supplies no default
- **THEN** preview asks only for the name and Rust type. The reader can supply the priority explicitly or repair it
  later

#### Scenario: Recover an interrupted creation

- **WHEN** publication stops after replacing the source and before saving the approved tag entry
- **THEN** sync finishes that entry exactly once if the source and view still match the recorded revisions
- **AND** if another edit conflicts, sync reports the affected file and preserves the source, view and recovery record

#### Scenario: Source publication did not start

- **WHEN** publication stops after recording the approved creation and both original files still match
- **THEN** sync clears the pending creation and leaves both files as they were

#### Scenario: An authored comment changes after preview

- **GIVEN** a creation preview with or without explicit stored values
- **WHEN** an editor adds a YAML comment to the tag view after a complete preview and before approval
- **THEN** execution rejects the old approval and preserves the comment and source

#### Scenario: Identical children under numbered parents

- **GIVEN** a creation preview links to `b.md#Existing.2/Summary` and both sections have identical summaries
- **WHEN** the two sections swap places before approval
- **THEN** execution rejects the old approval and leaves the destination source and tag view unchanged
- **AND** an edit to an unrelated file alone does not invalidate the approval

#### Scenario: A linked file changes during creation

- **GIVEN** Ardent has prepared the source and tag entry for an approved creation with a reference to `b.md`
- **WHEN** another editor changes `b.md` before Ardent publishes the source
- **THEN** Ardent reports the changed file and leaves the destination source and tag view unchanged
- **AND** a later sync does not publish the rejected edit

#### Scenario: An assignment arrives during source-only creation

- **GIVEN** Ardent prepared a heading with only format inputs and no destination tag view
- **WHEN** another editor adds a tag view targeting the new heading before publication
- **THEN** Ardent preserves the source and the editor's tag view and discards any pending edit

#### Scenario: A declaration supplies a selected child

- **GIVEN** a creation links to a child supplied by a tag on another node
- **WHEN** another editor removes that child from the project configuration during preparation
- **THEN** Ardent reports the changed configuration and leaves the destination source and tag view unchanged
- **AND** removing an unrelated assignment alone does not invalidate the edit

#### Scenario: A matching fingerprint has a live owner

- **GIVEN** a tag assignment in another file has the same fingerprint as a proposed node
- **WHEN** the other file changes but the original owner still exists
- **THEN** Ardent can publish the approved creation without an intervening sync
- **AND** if the owner disappears before publication, Ardent refuses the edit and preserves the assignment

#### Scenario: An assignment may have moved to the original parent

- **GIVEN** a tag assignment in another file has the same fingerprint as the selected parent
- **WHEN** the original owner disappears after preparation and before the first write
- **THEN** Ardent refuses creation and preserves both the source and the assignment, even without a precondition
- **AND** an unrelated change that leaves the original owner in place allows creation

#### Scenario: An excluded source still has a cached outline

- **GIVEN** a tag assignment in a cached source has the same fingerprint as a proposed node
- **WHEN** the project excludes that source before the next sync
- **THEN** preview and execution refuse a creation that would inherit the assignment
- **AND** Ardent preserves the source and the assignment

#### Scenario: Source input introduces a node with its own requirements

- **WHEN** the supplied Rust generic declaration includes an attribute whose type requires an authored property
- **THEN** Ardent creates the attribute without further questions and reports its missing property

#### Scenario: The parent supplies a named child's required property

- **WHEN** the selected parent supplies a default for `review.score` on its child named `count` and that field is
  created
- **THEN** the child inherits that value and creation writes no local override

#### Scenario: Creation would adopt a stored tag entry

- **WHEN** an existing tag entry would resolve to the proposed node or one of its new descendants
- **THEN** preview reports the conflict before approval, and execution preserves the source and the entry

#### Scenario: A tag file is protected against replacement

- **WHEN** the new node needs an authored tag entry and the operating system denies replacement of its tag file
- **THEN** approval reports the affected file and leaves the source unchanged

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

### Requirement: Edit a source node in single-file mode

From either single-file entry point, the outline edit binding SHALL follow the selected node's effective `edit-action`
and use its declared editor. An empty action SHALL leave the editor closed. Only source edits granted on that node and
supported by its format plugin SHALL be available.

#### Scenario: Edit the selected Rust function

- **WHEN** a reader selects a Rust function with the name edit action, presses `e`, changes the name and saves
- **THEN** the function name changes in the opened file and the refreshed outline and preview show the result
- **AND** the surrounding source is preserved and the edit creates no stored annotation

#### Scenario: Select a container without an edit

- **WHEN** the inspector shows an empty `edit-action` on a Rust parameter container and the reader presses `e` on that
  outline node
- **THEN** the node stays selected and no editor opens

### Requirement: Guard a single-file save

A save SHALL apply only to the file revision and node for which the edit was offered. The host SHALL verify the grant,
plugin support and structural effect of the proposed edit, and allow the calling view to validate the complete candidate
bytes before publication. If any check fails, the browser SHALL report the failure and preserve the file on disk.

#### Scenario: Another editor saves while a draft is open

- **WHEN** the reader opens a name edit, another editor changes the file, and the reader submits the draft
- **THEN** the browser reports a stale edit and the other editor's bytes remain on disk

#### Scenario: The caller rejects a valid source edit

- **WHEN** a caller opens a document with a validator and the candidate parses but fails the caller's validation
- **THEN** the reader sees the validation error and the original file stays intact

#### Scenario: Save from an embedded document

- **WHEN** a reader saves a permitted edit from another browser view and the candidate passes the caller's validation
- **THEN** the selected node's source changes in the actual file and the view can display the new outline and properties

### Requirement: Prepare plugin actions through a shared contract

Create, set and semantic rename SHALL use the same contract for declaration, discovery and preparation. An offer SHALL
identify its stable action ID, target, typed arguments and result. Given valid arguments and a snapshot, preparation
SHALL return outstanding properties or a verified edit with the resulting node path. Preparation and cancellation SHALL
preserve all project files.

#### Scenario: Discover and prepare a rename

- **WHEN** a caller discovers the test provider's `rust.rename` on `Engine::reset`
- **THEN** the offer identifies the target and required string argument `new-name`
- **AND** preparing `restart` returns the declaration's projected node path and replacements in the declaration and
  caller files
- **AND** submitting an argument of the wrong type fails before a write

#### Scenario: Retain the structural action interface

- **WHEN** a caller previews `create-node` and supplies the outstanding properties for a child
- **THEN** the completed preview returns the child's node path for a subsequent `set-property` request
- **AND** both actions retain their existing selectors, validation and write limits

### Requirement: Limit each workspace edit to its action grant

The host SHALL check the selected declaration's grant and each replacement's path and range. A semantic rename grant
SHALL cover the declaration and its resolved references in existing files within the configured project source scope,
including files without an outline. An unauthorized replacement SHALL reject the entire action.

#### Scenario: Review a resolved caller without an outline

- **WHEN** a granted rename changes a declaration and a resolved call in an eligible file without an outline
- **THEN** review includes both files, and approval permits both replacements without a separate grant on the caller
- **AND** a call to a different method with the same spelling keeps its original bytes

#### Scenario: Reject an excluded caller or a revoked grant

- **WHEN** the proposed rename also edits an excluded path, or the declaration loses its grant before approval
- **THEN** Ardent identifies the rejected path or grant and leaves every file as it was

#### Scenario: The provider supports an action without an owner grant

- **WHEN** a provider supports the selected node but its resolved type and tags do not declare the workspace action
- **THEN** neither caller offers that action, and a request naming its ID cannot prepare or publish it

#### Scenario: An edit includes an unrelated caller

- **WHEN** a provider proposes a replacement outside the declaration and references independently resolved for the
  selected node, even if the old text matches
- **THEN** the host rejects the entire edit before offering it for approval

#### Scenario: A tag assignment is stale

- **WHEN** a selected node has a stale tag assignment and a workspace provider is registered
- **THEN** the node keeps actions granted independently by its type, subject to its instance restrictions
- **AND** the stale assignment grants no workspace action

### Requirement: Inspect replacements from either caller

The outline and hosted agent SHALL show the same prepared replacements before approval. Each replacement SHALL identify
the file, the enclosing node when available, the position and the old and new text. Files without an outline SHALL use
line locations.

#### Scenario: Compare a rename requested from the outline and agent

- **WHEN** each caller previews the same rename at the same revision
- **THEN** each shows the same declaration under its node path and each resolved call at its location, including calls
  in a file without an outline
- **AND** cancellation from either caller preserves the files

### Requirement: Bind approval to the prepared edit and its resolution inputs

Approval SHALL authorize the exact prepared replacements once. Before publishing, the host SHALL recheck affected file
revisions, permissions and the inputs that could change the set of resolved callers, including file membership. If any
check fails or freshness cannot be established, the host SHALL require a new preview before writing any part of that
action.

#### Scenario: A new caller makes the displayed rename incomplete

- **WHEN** a reader previews a declaration and a caller, then adds a new source file with another resolved caller
- **THEN** approval reports a stale rename and leaves all three files untouched
- **AND** a fresh preview includes both callers, and accepting it writes exactly the replacements shown

#### Scenario: An existing file gains a reference

- **WHEN** a file with no displayed replacements changes in a way that could affect resolution
- **THEN** approval requires fresh review even if every displayed range still matches

#### Scenario: Publish the reviewed answer

- **WHEN** the provider would return different replacements on a second rename request but the reviewed snapshot and
  grants still match
- **THEN** approval publishes the reviewed edits without issuing a second rename request

### Requirement: Recover an interrupted workspace edit

The host SHALL report applied, failed and skipped replacements by file and location. After an interrupted publication,
recovery SHALL recognize completed writes, finish pending approved edits only while their inputs and permissions still
match, and preserve intervening edits. An unresolved conflict SHALL identify the affected files and retain the recovery
record.

#### Scenario: Resume after the first file reaches disk

- **WHEN** the declaration reaches disk and Ardent stops before it writes the caller
- **THEN** recovery recognizes the declaration, writes the pending caller once if its inputs still match, and syncs
- **AND** running recovery again leaves both files unchanged

#### Scenario: An editor changes the pending caller

- **WHEN** an external editor changes the caller after the declaration reaches disk but before recovery
- **THEN** Ardent reports the applied declaration and the conflicting caller, identifies remaining edits as skipped and
  preserves the external edit and recovery record

#### Scenario: An editor adds a source file during recovery

- **WHEN** a new in-scope source file changes the resolution inputs between publication and recovery
- **THEN** sync names the new file, reports the completed and skipped replacements, and retains the approval

#### Scenario: The reader undoes a published replacement before recovery

- **WHEN** an edit stops after publishing a file and an editor restores its original text
- **THEN** sync reports the file as a conflict and preserves the restored text and all pending files

#### Scenario: The filesystem cannot publish while preserving a concurrent save

- **WHEN** the filesystem cannot replace the reviewed file and safely detect and preserve a competing save
- **THEN** publication stops and reports the affected file

#### Scenario: Sync fails after the final replacement

- **WHEN** all replacements reach disk and sync fails
- **THEN** the outcome identifies every replacement as applied and reports the sync error separately
- **AND** retrying sync leaves the published source intact

### Requirement: Authorize one reviewed semantic rename

The outline and hosted agent SHALL submit the same stable action ID, target, revision and typed new name. A rename grant
on the selected declaration SHALL cover the approved replacements of its resolved references in files permitted by the
project write policy. Ardent SHALL show all replacements before approval, recheck grants and affected revisions, apply
only the approved edit, then sync. A stale or unauthorized edit SHALL reject the entire rename before the first write.

#### Scenario: Rename a method across two files

- **WHEN** a reader renames `Engine::reset` to `restart` and another file calls both `Engine::reset` and `Timer::reset`
- **THEN** the preview includes the declaration and its resolved caller, even when the caller has no rename grant
- **AND** after approval, only the declaration and its resolved call change and both affected files are synced

#### Scenario: Submit the same request through the agent

- **WHEN** the hosted agent proposes the same rename on the same revision
- **THEN** it presents the same replacements for approval and uses the same grant and project write policy
- **AND** cancellation leaves the source files untouched

#### Scenario: One replacement falls outside the write policy

- **WHEN** a server response includes a replacement in an excluded path alongside edits to writable project files
- **THEN** Ardent names the excluded path and rejects the entire rename without changing any file

#### Scenario: An ignored module gains a caller after startup

- **WHEN** a module included by Rust but ignored by Git gains a reference after the server starts
- **THEN** the first rename preview reports the excluded module before asking for approval

#### Scenario: A caller changes after preview

- **WHEN** a caller file changes between preview and approval, or the declaration loses its grant
- **THEN** Ardent rejects the approved edit before writing, preserves the external change and requires a fresh preview

### Requirement: Review and recover module moves

A module rename SHALL preview each independently authorized file or directory move alongside its text edits. Approval
SHALL bind the source, destination and reviewed contents. Publication SHALL preserve unrelated files and refuse occupied
destinations. After interruption, sync SHALL verify progress and complete only the outstanding operations.

#### Scenario: Rename a file-backed module

- **WHEN** a caller renames `mod garden;` to `mod orchard;` and the server proposes moving its module file or directory
- **THEN** the caller sees each old and new path before approval
- **AND** canceling the preview leaves all paths and contents intact

#### Scenario: The move destination or its contents change

- **WHEN** a destination appears or a source in the reviewed directory changes before publication
- **THEN** Ardent reports the conflict and preserves the competing change

#### Scenario: Sync resumes after one module move

- **WHEN** approval has published the text edits and one of two module moves
- **THEN** sync verifies the completed work before applying the pending move and clearing the approval
- **AND** if recovery encounters a conflict, it reports completed and outstanding moves and explains how to withdraw
  approval

#### Scenario: Restoring a captured source across restarts

- **WHEN** recovery or withdrawal restarts after restoring the original name and before flushing both directories
- **THEN** it flushes both affected directories before retiring the capture checkpoint

### Requirement: Preserve the edit outcome across cancellation

Ardent SHALL report an edit as cancelled without changes only when it can establish that no part committed and no
pending approval can still publish it. Once publication starts, Ardent SHALL account for completed writes and preserve
the information needed to recover an interrupted edit. A committed edit followed by a failed sync SHALL remain committed
even if the caller requests cancellation.

#### Scenario: Cancel while waiting to edit

- **GIVEN** another session holds the project lock and an edit is still cancellable
- **WHEN** the caller cancels the queued edit and the other session releases the lock
- **THEN** the cancelled edit changes neither source nor authored views
- **AND** a later sync cannot publish that edit

#### Scenario: Two approved requests use the same revision

- **GIVEN** two callers reviewed different changes to the same source revision
- **WHEN** the first edit commits before the second can write
- **THEN** Ardent preserves the first edit and rejects the obsolete request
- **AND** the second caller must review a new candidate before publishing it

#### Scenario: Permission changes during a rename check

- **WHEN** a reader approves a rename and the grant is revoked while the language server verifies references
- **THEN** Ardent rejects the edit before replacing any file and preserves the intervening change

#### Scenario: Interrupt an edit after the first replacement

- **WHEN** an approved edit stops after the declaration reaches disk and before its caller changes
- **THEN** the outcome identifies the applied declaration and the outstanding caller
- **AND** sync checks the retained approval, permissions and revisions before completing any pending write
- **AND** repeated recovery leaves completed edits intact

#### Scenario: Cancel as sync fails after a write

- **WHEN** a source edit commits and the caller requests cancellation as its following sync fails
- **THEN** the result identifies the committed edit and the sync failure separately
- **AND** retrying sync leaves the edited source unchanged and never repeats the action

### Requirement: Choose an eligible destination parent

Project discovery SHALL show the selected subtree and eligible parents by node path, including the current parent and
tracked file roots where valid. The current parent SHALL offer sibling placements. Reparenting SHALL take a destination
node path and place the subtree at the new parent’s insertion point. Direct requests SHALL pass the same checks as
discovery.

#### Scenario: Choose another file or the current parent

- **WHEN** a caller lists actions for a movable section with a sibling and an eligible destination file root
- **THEN** the caller sees the existing sibling placements and the destination file path
- **AND** the caller can preview `move-node into <parent>` for that root without supplying a sibling

#### Scenario: Bypass the destination picker

- **WHEN** a caller submits a file root as source, a destination within the subtree, an untracked file or an
  incompatible format
- **THEN** Ardent identifies the invalid selection and preserves all source and authored data
- **AND** a sibling placement naming a node under another parent still fails

### Requirement: Verify one reviewed relocation

Both callers SHALL see every replacement before approval. Ardent SHALL independently verify the source scope,
destination, move and receipt grants for each subtree, write policy, affected revisions and the projected result before
publishing. One approval SHALL cover only the selected subtree, its required related moves, boundary changes and
authorized repairs. Cancellation or rejection before publication SHALL leave all files intact.

#### Scenario: Confirm a move without requiring a build

- **WHEN** Ardent has applied the reviewed source changes and completed sync
- **THEN** Ardent SHALL report success to the outline and agent without requiring a build
- **AND** success does not guarantee compilation. The user or agent checks the result with the project’s build and
  tests.

#### Scenario: Reparent within one file

- **WHEN** the reader approves a move from one parent to another earlier in the same file
- **THEN** the result contains the subtree exactly once at the intended parent with descendants, documentation and
  attributes intact
- **AND** unrelated bytes and sibling order are unchanged

#### Scenario: Reject an edit outside the project write policy

- **WHEN** a required repair would change an excluded file
- **THEN** Ardent names the path before offering approval and leaves every file intact

#### Scenario: Change an input after preview

- **WHEN** the destination changes, a grant expires, a new caller appears or the write policy changes
- **THEN** approval fails before the first write and identifies the stale or denied input
- **AND** Ardent requires a fresh preview for a changed edit

#### Scenario: Additional semantic evidence leaves the edits unchanged

- **WHEN** a fresh check discovers a different caller or dependency target but proposes the same edits
- **THEN** Ardent rejects the old approval before writing or resuming publication
- **AND** a different order of the same reference locations does not invalidate approval

#### Scenario: Return a result in another file

- **WHEN** the approved transfer from one file to another succeeds
- **THEN** the action returns the selected node’s new node path and revision, even if a different node occupies the old
  path

#### Scenario: Deny one related move

- **WHEN** a required implementation member lacks a move grant, its receiving block denies receipt or its file is
  excluded from writes
- **THEN** the outline and agent identify the denied edit and offer no approval for the remaining edits
- **AND** all source files, views and project settings remain unchanged

#### Scenario: Cancel a review across files

- **WHEN** either caller reviews a declaration and two related moves in different files
- **THEN** one review shows every source and destination, the corresponding edits and all affected callers that need
  repairs
- **AND** declining the review leaves every file intact

#### Scenario: A new implementation inherits the default after preview

- **WHEN** a new implementation would gain the default but would leave all proposed replacements unchanged
- **THEN** Ardent rejects the previous approval before writing or resuming publication and identifies the changed scope

#### Scenario: Recover related moves together

- **GIVEN** the declaration and two definitions have distinct view entries and incoming references
- **WHEN** publication stops after a partial write and the reader runs sync with matching inputs
- **THEN** sync completes only pending writes and every moved node retains its own view entries and references
- **AND** another sync duplicates neither a definition nor a view entry

### Requirement: Resolve outstanding creation values by owner and property

The terminal, CLI and hosted agent SHALL ask only for missing format inputs and identify each by input name, owner and
qualified property. The host SHALL scan the proposed insertion before resolving stored assignments. It SHALL resolve
those assignments on actual node paths, check the declared types, choices and references, and pass only unique writable
values to the writer. Execution SHALL reject a stale scope or missing format input.

#### Scenario: Keep stored assignments pending until the format can create the node

- **GIVEN** a format needs two inputs and the caller supplies the first and a stored value
- **WHEN** the caller requests a preview
- **THEN** preview asks only for the second input and keeps the same scope
- **WHEN** the caller repeats the values and supplies the second input
- **THEN** preview checks the stored value against the scanned node and approval preserves it even if the child inherits
  a default

#### Scenario: The parent gains a tag during a partial preview

- **GIVEN** the format already permits the requested child
- **WHEN** the parent gains a tag that supplies no child defaults
- **THEN** the previous scope expires even if the format inputs stay the same

#### Scenario: Override an optional system property

- **GIVEN** a new node has writable properties `system.root.description` and `review.description`
- **WHEN** a caller supplies `--description summary`
- **THEN** preview reports both matches and accepts either qualified name without a requirement

#### Scenario: Reject stale approval for an optional property

- **GIVEN** a preview includes a contribution to an optional property
- **WHEN** the property's formula changes
- **THEN** the old scope and approval expire and execution leaves the source and stored values intact

#### Scenario: Resolve an explicit override on the created field

- **GIVEN** a new union field named `count` inherits an estimate of 5
- **WHEN** a caller supplies `--count/review.priority 3` and approves the result
- **THEN** the field stores priority 3 and continues to inherit its estimate
- **AND** the format's role `first-field` cannot stand in for the actual field path

#### Scenario: Locate an invalid stored value

- **GIVEN** a union and its new field both accept `review.priority`
- **WHEN** the caller supplies `--priority 3 --count/priority bad`
- **THEN** the error names `review.priority` and the node path of the field named `count`

#### Scenario: Refuse conflicting or unauthorized assignments

- **WHEN** a caller supplies an unknown path, a read-only property or an ambiguous short name
- **THEN** preview reports the error and leaves source and views unchanged
- **WHEN** two supplied names select the same declaration on the same node
- **THEN** Ardent rejects the duplicate before writing

#### Scenario: Change a named child default before approval

- **WHEN** a parent changes the default for a named child's property after preview
- **THEN** the old scope and approval expire even if the caller supplied a local contribution
- **AND** execution preserves the source and stored values

#### Scenario: Check a stored date on its actual owner

- **WHEN** a caller supplies an invalid stored date and omits the required format name
- **THEN** preview asks for the missing name
- **WHEN** the caller supplies the name and repeats the date
- **THEN** preview reports the date error and preserves the source and views

#### Scenario: List creation actions

- **WHEN** the reader lists actions on a node that can create a child with an optional stored reference
- **THEN** listing skips the lookup of that reference's targets

#### Scenario: Separate live choices from the offer

- **GIVEN** a type declares a writable stored reference and the caller omits it
- **WHEN** the available targets change in another file
- **THEN** preview keeps the scope without scanning the project for targets
- **AND** supplying a reference uses the current targets

#### Scenario: Confirm a suggested priority

- **GIVEN** two tags require `review.priority` on a new field and the property defaults to 5
- **WHEN** a caller supplies the field's name and type
- **THEN** preview completes without requesting or storing a priority
- **WHEN** the caller explicitly supplies 5 and approves the edit
- **THEN** the new node owns 5 through sync and reopen

#### Scenario: The same declaration belongs to two children

- **WHEN** the format requires the same qualified input on two new children and only the first has received an answer
- **THEN** preview requests the property only on the second child
- **AND** an absent date or an intrinsic zero outside the permitted range supplies no suggestion

#### Scenario: Complete a calculation from its inputs

- **WHEN** a required due date follows from a required start date that the caller supplies
- **THEN** preview requests no separate due date
- **AND** if the calculation fails, Ardent reports the failure on the created node

### Requirement: Explain an action's preconditions

For each otherwise eligible action, discovery SHALL explain failed preconditions whose inputs are known. A check waiting
for an argument SHALL remain undecided until that argument is available. Discovery SHALL neither prompt nor execute. No
rule result SHALL grant permission, override an instance restriction or confer provider support.

#### Scenario: Wait for the next period

- **GIVEN** a fixture grants `@task.markDone` and the next period starts on December 18
- **WHEN** a caller inspects the task on December 17
- **THEN** the action is unavailable with the period rule's message and the task remains valid
- **WHEN** the caller runs it on December 18 with the grant still valid
- **THEN** the action succeeds
- **AND** the same date with a revoked grant or a disabled action gives no permission

#### Scenario: Supply the outstanding argument

- **WHEN** a property choice is known but its proposed value is missing
- **THEN** discovery explains any failed receiver-only rule and defers checks that need the value
- **AND** preview with a supplied value checks it against its declared type and preconditions

#### Scenario: Check each placement before offering a move

- **GIVEN** a rule allows a move before one sibling and into one parent
- **WHEN** a caller lists the available moves
- **THEN** Ardent offers those placements and explains why it rejected the others

#### Scenario: Reject creation before asking for initial values

- **WHEN** the requested child type fails a precondition
- **THEN** the child picker omits that choice and direct preview reports the rule without requesting a title

### Requirement: Recheck each action before publication

Ardent SHALL recheck structural validity, revisions, support, grants, typed arguments and preconditions before
publication. Recovery SHALL finish an action already started.

#### Scenario: Bypass discovery

- **WHEN** a caller submits a direct property edit with a typed value that fails a precondition
- **THEN** Ardent rejects it with the rule, target and message and preserves the source and views

#### Scenario: An assignment is unconfirmed during discovery

- **WHEN** a node has an unconfirmed tag assignment
- **THEN** discovery preserves independent type grants and instance restrictions
- **AND** the assignment grants no additional actions
- **AND** execution still checks the current assignment before writing

#### Scenario: An input changes without a source revision change

- **GIVEN** the reader reviewed a permitted action
- **WHEN** a stored value or the clock changes before approval and the precondition now fails
- **THEN** Ardent refuses execution without publishing even if the source bytes and arguments still match

#### Scenario: A creation precondition reads a calculated reference

- **GIVEN** a creation precondition passes because a calculated property refers to a node in another source
- **WHEN** an editor removes that node after preparation and before the first write
- **THEN** Ardent rejects the creation and preserves the destination source and tag view
- **AND** changing only a reference in a branch the rule skips leaves the creation permitted

#### Scenario: A stored value changes during creation

- **GIVEN** a creation precondition reads a deadline through a property or a view entry
- **WHEN** another editor changes the deadline after preparation without changing the entry ID or node path
- **THEN** Ardent checks the current deadline before the first write
- **AND** if the rule fails, Ardent preserves the source and the editor's change and discards the pending edit
- **AND** a deadline that still satisfies the rule allows creation

#### Scenario: A creation window closes during preparation

- **GIVEN** a time-based precondition permitted creation when Ardent began preparing the edit
- **WHEN** the window closes before Ardent exchanges the source
- **THEN** Ardent reports the failed precondition, preserves the source and tag view and discards the pending edit

#### Scenario: A move crosses the end of its time window

- **GIVEN** Ardent checked the move's preconditions and wrote the first file
- **WHEN** the time window closes before Ardent writes the destination
- **THEN** Ardent finishes the same move, including after an interruption and sync
- **AND** Ardent still checks grants, revisions and conflicts before writing

#### Scenario: Evaluate a moved subtree at its proposed destination

- **WHEN** a move carries stored properties and required children to a new parent
- **THEN** Ardent preserves them and reports any invariant failures on the resulting subtree and its ancestors

#### Scenario: Check an entire workspace edit

- **WHEN** an approved move would now violate an invariant in one affected file
- **THEN** Ardent publishes the authorized workspace edit and reports the failure in the affected file
