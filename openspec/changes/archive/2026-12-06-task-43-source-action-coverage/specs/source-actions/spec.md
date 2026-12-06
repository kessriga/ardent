# Concrete action choices

## MODIFIED Requirements

### Requirement: Discover and invoke actions without interaction

Ardent SHALL let callers list and invoke actions on a node path without a terminal. Discovery SHALL report the permitted
verb, action arguments and permitted selector values. Noninteractive create commands SHALL accept the child type
followed by initialization values in preview order. Ardent SHALL report missing or invalid properties before writing.
The CLI SHALL advertise `create-node`, `delete-node` and `set-contents` and accept `create`, `delete` and
`edit-contents` as aliases.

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
- **THEN** it can identify the verb `create-node`, required `child-type` selector and permitted value `rust.fn`
- **AND** previewing that choice requests `root.name` on the new function with the Rust identifier and local name
  constraints
- **AND** inspecting the signature leaves source and authored project data unchanged

## ADDED Requirements

### Requirement: Resolve the same creation and property choices for both callers

For the same node path and revision the picker and hosted agent SHALL expose the same concrete choices, grant sources,
availability, action arguments and initialization requirements. Child creation SHALL require an effective grant on the
parent's type or assigned tags and a format offer at the insertion point. Execution SHALL recheck selector membership,
restrictions, arguments and supplied property values before publishing.

#### Scenario: Select a child type before entering values

- **WHEN** a caller supplies the `rust.field` selector on a struct with a written braced field list
- **THEN** the action has all its arguments, and preview requests `root.name` and `rust.field.declared-type` on the
  field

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

#### Scenario: Fill in two names during union creation

- **WHEN** preview receives the union's name and its required first field still lacks a name and a type
- **THEN** it requests only the first field's `root.name` and `rust.field.declared-type`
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

### Requirement: Publish required authored properties with the created node

A creation that needs authored values SHALL preview the source insertion and the typed fields for the new nodes'
per-source tag view together. Approval SHALL recheck both inputs, preserve other entries, and anchor each new entry to
the verified owner. Sync SHALL recover an interrupted publication under the project lock.

#### Scenario: A Rust field requires a review priority

- **WHEN** a project requires an integer `review.priority` on each Rust field and supplies no default
- **THEN** preview requests the priority alongside the field's name and declared type
- **AND** approval writes the named, typed field to Rust and the approved integer to its entry in `@tags.yaml`

#### Scenario: Recover an interrupted creation

- **WHEN** publication stops after replacing the source and before saving the approved tag entry
- **THEN** sync finishes that entry exactly once if the source and view still match the recorded revisions
- **AND** if another edit conflicts, sync reports the affected file and preserves the source, view and recovery record

#### Scenario: Source publication did not start

- **WHEN** publication stops after recording the approved creation and both original files still match
- **THEN** sync clears the pending creation and leaves both files as they were

#### Scenario: An authored comment changes after preview

- **WHEN** an editor adds a YAML comment to the tag view after a complete preview and before approval
- **THEN** execution rejects the old approval and preserves the comment and source

#### Scenario: Source input introduces a node with its own requirements

- **WHEN** the supplied Rust generic declaration includes an attribute whose type requires an authored property
- **THEN** preview requests that property on the attribute before approving the generic declaration

#### Scenario: The parent supplies a named child's required property

- **WHEN** the selected parent supplies a default for `review.score` on its child named `count` and that field is
  created
- **THEN** preview accepts the inherited value, and creating the child leaves that value inherited

#### Scenario: Creation would adopt a stored tag entry

- **WHEN** an existing tag entry would resolve to the proposed node or one of its new descendants
- **THEN** preview reports the conflict before approval, and execution preserves the source and the entry

#### Scenario: A tag file is protected against replacement

- **WHEN** the new node needs an authored tag entry and the operating system denies replacement of its tag file
- **THEN** approval reports the affected file and leaves the source unchanged
