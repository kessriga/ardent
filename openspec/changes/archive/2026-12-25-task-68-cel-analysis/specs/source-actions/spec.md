# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Publish required authored properties with the created node`
- TO: `### Requirement: Publish supplied properties with the created node`

## MODIFIED Requirements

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
