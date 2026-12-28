## ADDED Requirements

### Requirement: Review one complete Markdown heading rename

For a project Markdown heading, Ardent SHALL prepare the same `set-property system.root.name` edit with or without
review. The proposal SHALL include the source replacement, old and new node paths, affected tag assignments, stored
fields, declarations, reference rewrites and the revisions of the inputs used. Preview SHALL show the source diff and
summarize the other effects by owner and file. A preview or unfinished draft SHALL confer no write permission.

#### Scenario: Review a rename with effects outside the source file

- **GIVEN** `notes.md#Plan` has the tag `review` and stored `review.priority` of 3
- **AND** a view entry on `other.md#Index` and a project declaration both reference `notes.md#Plan`
- **WHEN** a caller previews `set-property name Design` on the heading
- **THEN** the CLI and terminal reviews show the heading edit and the resulting node path `notes.md#Design`
- **AND** they identify the retained assignment and priority, the incoming reference and the declaration rewrite
- **AND** cancelling leaves the source, structure, configuration and views unchanged

#### Scenario: Reattach an entry at the new node path

- **GIVEN** an orphaned tag assignment at `notes.md#Design` supplies a priority that violates an invariant
- **WHEN** a caller previews renaming `Plan` to `Design`
- **THEN** the review identifies the assignment, its priority and the resulting error
- **AND** adding the assignment after preview invalidates the old approval
- **AND** if the rename would bring a second assignment to that node, Ardent reports the conflict before writing

#### Scenario: A tag supplies a child with a conflicting assignment

- **GIVEN** a tag on `Plan` supplies the child `approval` with its own assignment
- **AND** an orphaned assignment points to `notes.md#Design/approval`
- **WHEN** a caller previews or directly requests the rename to `Design`
- **THEN** Ardent reports both assignments would land on the same child and leaves the files unchanged

#### Scenario: A destination assignment moves between views

- **GIVEN** a tag view for another file holds an orphaned assignment for `notes.md#Design`
- **WHEN** the caller previews renaming `Plan` to `Design`
- **THEN** the review identifies both views and shows the errors the assignment causes on the renamed heading
- **AND** creating or editing the destination view after preview invalidates approval

#### Scenario: A reattached tag supplies a new child

- **GIVEN** an assignment at the destination supplies a child that the original heading lacks
- **AND** a stored value on that child violates an invariant
- **WHEN** a caller previews the rename
- **THEN** the review shows the child's resulting node path and the failed invariant

#### Scenario: A retained entry refers to the heading

- **GIVEN** a view entry on a deleted node still references the heading
- **WHEN** a reader changes the heading's name
- **THEN** Ardent rewrites the reference and preserves the deleted anchor without requiring a live node for it

#### Scenario: A large stored value moves with the heading

- **WHEN** a caller previews a rename that moves a long comment
- **THEN** the review identifies the field and shows its character count
- **AND** replacing the comment with another of the same length invalidates the approval

#### Scenario: A view supplies a required value without an action precondition

- **GIVEN** a checkbox under the heading has a stored deadline and an invariant that requires one
- **AND** the project declares no preconditions
- **WHEN** Ardent checks the owners and previews the rename
- **THEN** both checks use the stored deadline and agree with sync

#### Scenario: Submit the same edit with and without review

- **GIVEN** two identical projects with the same stored priority and incoming reference to `notes.md#Plan`
- **WHEN** one caller runs the rename directly and another runs it with the digest from `action preview`
- **THEN** both return the same resulting node path and publish the same authored changes
- **AND** reusing the old approval after publication cannot apply another edit

#### Scenario: A heading edit leaves a requirement unsatisfied

- **GIVEN** a required calculation returns a value for `Plan` and returns `null` for `Design`
- **WHEN** the reader saves the permitted name change
- **THEN** Ardent keeps `notes.md#Design`, reports the missing value there and leaves the formula editable

### Requirement: Detect changes to the complete rename before writing

Ardent SHALL bind a heading rename to the identities and revisions of all files it will replace. It SHALL recheck
recorded reads, including absence, original owners, numbered positions and the set of incoming references. A change to
any replacement target or to the proposed effects SHALL invalidate the proposal. A change elsewhere SHALL leave it
usable if the same identities, effects and permissions still hold and all checks pass.

#### Scenario: A tag changes the result after preview

- **GIVEN** approval covers an assignment that will reattach at the new node path
- **WHEN** a change to the tag definition makes a child and its stored assignment appear there
- **THEN** Ardent requires fresh approval even if the original views are unchanged
- **AND** if the definition changes after staging, Ardent stops before it writes the heading

#### Scenario: An external rename leaves old anchors and references

- **GIVEN** another editor renamed a heading without running sync
- **WHEN** a comment and an incoming reference follow the heading by fingerprint
- **THEN** preview identifies both views and a later change to either view invalidates approval

#### Scenario: Another document has the same fingerprint

- **GIVEN** a stored path disappeared and its fingerprint matches both the renamed heading and another tracked node
- **WHEN** Ardent prepares the rename
- **THEN** it uses the same match, previous path and unconfirmed status as a full sync
- **AND** if a new match changes that result before publication, Ardent stops before it writes the source

#### Scenario: A declaration follows a heading by fingerprint

- **GIVEN** a declaration still references a descendant under a previous heading name
- **WHEN** the stored fingerprint identifies the descendant under the proposed name
- **THEN** the review identifies the declaration owner and the rename saves the recovered reference

#### Scenario: A declaration has no fingerprint of its own

- **GIVEN** a declaration names a missing node and a view still stores its confirmed fingerprint after a marker was
  removed
- **WHEN** the fingerprint matches both the proposed heading and a node in another file
- **THEN** the rename leaves the declaration unchanged
- **AND** if only the proposed heading matches, the preview includes the declaration repair

#### Scenario: A view plugin checks an affected entry

- **WHEN** an enabled view plugin normalizes a field using the proposed project outlines
- **THEN** Ardent includes the normalized value in the change it checks and saves
- **AND** an invalid manifest that protects an affected view stops the rename even when the plugin is disabled

#### Scenario: A field and a reference change on the same entry

- **WHEN** a heading rename rewrites a link and changes the first backlink's summary in the same view entry
- **THEN** review describes the reference update and shows the new stored summary

#### Scenario: A contributing entry moves after approval

- **GIVEN** a reader approves a rename that stores the first backlink's summary
- **WHEN** another editor moves the first backlink's anchor to a different file and changes the order
- **THEN** Ardent rejects the old approval before writing
- **AND** a new preview shows the old anchor, the recovered node path and the new summary
- **AND** Ardent checks the current owner at the recovered node path
- **AND** applying the new approval leaves unrelated stale views unchanged

#### Scenario: An unrelated view starts using a plugin

- **GIVEN** a reader has approved a heading edit
- **WHEN** another reader adds the first stored entry for an enabled plugin
- **AND** the entry leaves the proposed changes, permissions and owners unchanged
- **THEN** execution accepts the original approval

#### Scenario: A backlink summary already fails

- **WHEN** a heading edit leaves an entry with a failing summary unchanged and never reads its summary
- **THEN** sync reports the failure and both direct and approved edits remain available whether the entries share a view
  file or live in separate files
- **BUT** if the edit changes that entry or reads its summary directly or through another summary, preview and execution
  report the failure before writing

#### Scenario: An affected entry shares its ID with another view

- **WHEN** the planner decides which entry keeps the ID
- **THEN** it follows sync's preservation and ordering rules and includes the replacement in review
- **AND** a duplicate ID on two unrelated entries waits for standalone sync, even if one shares a file with an affected
  entry

#### Scenario: Two entries in the same file supply backlinks with a duplicate ID

- **GIVEN** a changed entry stores the first backlink's summary and two entries supplying backlinks share an ID
- **WHEN** assigning a new ID changes which backlink comes first
- **THEN** preview identifies both entries by file, original position and anchor and says which keeps the ID
- **AND** direct and approved execution save the new first summary
- **AND** a fresh sync preserves the entry order and summary

#### Scenario: A different entry keeps a duplicate ID after preview

- **GIVEN** an affected entry will receive a new ID and a separate view will keep the original ID
- **WHEN** the position or anchor of the entry keeping the ID changes in that view
- **THEN** execution refuses the old approval before writing
- **AND** an unrelated field edit on another entry in that read-only view leaves approval valid

#### Scenario: Several preserved entries keep the same affected ID

- **GIVEN** a heading edit will replace an ID that several preserved entries share
- **WHEN** a caller previews the edit
- **THEN** review identifies every preserved owner by file, original position and anchor and reports the remaining
  conflict
- **AND** adding, removing or changing any of those identities invalidates approval before publication
- **AND** a fresh approval permits the replacement and leaves the preserved owners unchanged

#### Scenario: A backlink provider needs metadata

- **GIVEN** a changed entry reads a backlink from another view where an entry lacks an ID and creation time
- **WHEN** assigning an ID changes the order of the entries
- **THEN** review identifies the file and each affected entry by anchor and original position
- **AND** it shows the assigned ID, the addition of a creation time and each new position
- **AND** publication saves the entries in the reviewed order

#### Scenario: A plugin changes which entries receive metadata

- **GIVEN** a preview includes a view where an entry lacks an ID or creation time
- **WHEN** a plugin reads a changed outline and the resulting plan changes which entries get metadata or their order
- **THEN** Ardent rejects the old approval before writing
- **AND** a different clock reading alone leaves approval valid

#### Scenario: A later step uses generated entry metadata

- **GIVEN** the first step of a hosted plan supplies a missing entry ID or creation time
- **WHEN** a later step uses the same view
- **THEN** preflight and execution use the values that the later step saw during review

#### Scenario: A moved entry also changes its node path

- **GIVEN** a view for another file holds an entry anchored to the heading's original node path
- **WHEN** the rename changes the path and moves the entry to the heading's view
- **THEN** approval covers both views, including a destination created after preview

#### Scenario: A stale assignment would collide after sync

- **GIVEN** another editor renamed a heading without updating its tag assignment
- **WHEN** the assignment follows the heading by fingerprint and conflicts with a destination assignment
- **THEN** Ardent reports the duplicate before it saves the heading

#### Scenario: The merged view exceeds a storage limit

- **WHEN** either the resolved source view before a move or the merged destination exceeds the writer's byte limit or
  the reader's YAML node limit, including metadata that sync adds
- **THEN** both direct execution and preview reject the rename before any authored file changes

#### Scenario: An unrelated field changes in a view that needs rewriting

- **GIVEN** the preview includes a reference rewrite in a view with several entries
- **WHEN** another editor changes a different entry in the same view file after preview
- **THEN** execution names the changed file, preserves the source and the external edit, and requires fresh review
- **AND** the same edit to a separate view with no effect on the action leaves approval valid

#### Scenario: A new incoming reference to an unnumbered heading appears

- **GIVEN** the proposed rename includes every known reference to `notes.md#Plan`
- **WHEN** another view gains its first reference to that heading after preparation, including in a newly created file
- **THEN** the direct or approved request stops before writing and a fresh preview includes the new reference
- **AND** removing a reviewed reference also invalidates the proposal

#### Scenario: An absent tag view becomes relevant

- **GIVEN** the heading has no tag view when Ardent prepares the rename
- **WHEN** another editor adds an assignment that disables the name edit before publication
- **THEN** Ardent refuses the rename and preserves the assignment and all source bytes

#### Scenario: A possible assignment still has an owner

- **GIVEN** another file has a tag assignment with the heading's fingerprint and a stale or missing structure
- **WHEN** an unrelated edit leaves the original owner in that source
- **THEN** the assignment stays with its owner and the rename can proceed
- **WHEN** the owner instead disappears and the assignment could move to the heading
- **THEN** Ardent reports the conflict and preserves both the heading and the assignment

#### Scenario: Another section gains a reference

- **GIVEN** a reader previews renaming `notes.md#Plan`
- **WHEN** a separate view gains a reference to `notes.md#Elsewhere/list.1/item.1`
- **THEN** both the CLI and the terminal browser still accept the original approval

#### Scenario: A reference becomes live at the destination

- **GIVEN** a preview renames `Plan` to `Design`
- **WHEN** an editor adds a reference to `notes.md#Design` in another view before publication
- **THEN** Ardent preserves the view and refuses the stale rename
- **AND** a fresh preview identifies the owner even when the stored reference already has the destination's fingerprint
  and confirmed status
- **AND** a reference that needs no storage changes can become live without rewriting its view

#### Scenario: A removed marker used to point into the renamed subtree

- **GIVEN** a comment has no remaining marker for a missing child but retains the old reference in `refs`
- **WHEN** a caller renames the parent heading and the comment has no other role in the edit
- **THEN** the rename leaves the comment unchanged even if its owner is missing

#### Scenario: Positions change without a change to the heading text

- **GIVEN** a preview selects one of two identically named sections with distinct stored entries
- **WHEN** another action exchanges their numbered positions while the source bytes remain identical
- **THEN** Ardent rejects the old approval and preserves the new positions and entries

### Requirement: Authorize a heading rename immediately before publication

Under the project and source locks Ardent SHALL recheck the selected node, typed arguments, structural effect, format
ownership and support, grants, restrictions, input revisions and preconditions with the current clock. Only a complete
change that passes these checks SHALL authorize one publication. A rejection before the first write SHALL preserve all
authored files and leave no pending edit that sync could finish.

#### Scenario: An editor changes a view during the final checks

- **GIVEN** Ardent has staged a rename and loaded the current inputs
- **WHEN** an editor changes a replacement file, adds an incoming reference or disables the edit during validation
- **THEN** Ardent preserves the external change, leaves the heading in place and discards the pending receipt

#### Scenario: Another assignment loses its owner during validation

- **GIVEN** a tag assignment in another file has the same fingerprint as the heading
- **WHEN** the owner disappears, an ignore rule excludes it or a new view introduces the unowned assignment during
  validation
- **THEN** Ardent stops before exchanging the source and discards the pending receipt

#### Scenario: The source loses its format during validation

- **WHEN** an ignore rule excludes the source or the installed format component disappears during the final checks
- **THEN** Ardent rejects the rename before writing

#### Scenario: The format manifest changes during validation

- **WHEN** the manifest adds a precondition without changing the format component
- **THEN** Ardent rejects the staged edit and evaluates the new precondition on retry

#### Scenario: A file read only by a precondition becomes unavailable

- **GIVEN** a precondition reads a reference to a node in another file
- **WHEN** an ignore rule excludes that file or its format changes during validation
- **THEN** Ardent refuses the edit before it saves the heading

#### Scenario: The clock changes the inputs a rule reads

- **WHEN** the final check of a time condition succeeds by reading a previously unchecked reference
- **THEN** Ardent requests a retry and leaves the source unchanged

#### Scenario: Permission changes during preparation

- **WHEN** the grant disappears, the provider ceases to support the edit or a restriction takes effect after the
  candidate is ready
- **THEN** both direct and reviewed execution refuse the rename before the first write
- **AND** the diagnostic identifies the affected target and reason

#### Scenario: A stored input changes in a file the rename will only read

- **GIVEN** a precondition requires a stored priority of at least 3 and the current value is 3
- **WHEN** the priority changes to 2 before publication with no source edit
- **THEN** Ardent reports the failed rule, target and message and keeps the new priority
- **WHEN** the priority instead changes to 4 and the same proposal still passes every check
- **THEN** Ardent publishes the rename and keeps 4

#### Scenario: The time window closes after staging

- **WHEN** a time precondition expires while Ardent checks the files for a staged rename
- **THEN** Ardent rejects the action and removes its pending intent
- **AND** running sync again leaves the heading, assignments, stored values and incoming references as they were
