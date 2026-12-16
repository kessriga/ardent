# Spec Delta

## MODIFIED Requirements

### Requirement: Custom tag declarations and stored values

A project tag definition SHALL accept a `base` tag ID, an optional six-digit `#RRGGBB` color and named, typed members.
Omitting `base` SHALL select `system.tag`. It MAY list contributing prototypes in `tags`. Entries SHALL store tag IDs in
`fields.tags` and direct values under declaration-qualified keys in `fields`. Ardent SHALL validate references and value
types and preserve invalid data for correction.

#### Scenario: Declare a member

- **WHEN** a project declares a member
- **THEN** it accepts the type alone or a mapping with `type`, optional `description` and optional `allowed-values`
  containing literals of that type
- **AND** the optional Boolean `inline` defaults to false and `show-when-empty` defaults to true

#### Scenario: Store a reference to a tag

- **WHEN** a project member declares `type: tag`
- **THEN** its value is a tag ID from the resolved catalog of built-in, project, format plugin and view plugin tags
- **AND** an explicit `allowed-values` list restricts that choice to the listed tags
- **AND** an attempt to write an unknown or disallowed tag fails and preserves the stored value

#### Scenario: Distinguish two stored priorities

- **WHEN** an anchored entry has `tags: [urgent, review]`, `issue.priority: 3` and `review.priority: 1` under `fields`,
  and both declarations specify integers
- **THEN** the browser reads both values for that node and saving review priority 2 changes only `review.priority`
- **AND** an unknown tag or a text value for an integer field produces a diagnostic naming the file and offending key or
  tag

#### Scenario: Read existing declarations and write descriptions

- **WHEN** a project uses the `visible` member key
- **THEN** Ardent reads it as `inline`
- **AND** tag and member descriptions live with their declarations, while an authored node description lives in its
  per-source entry as `system.root.description`

#### Scenario: An obsolete base key is present

- **WHEN** a project tag definition contains `type`
- **THEN** the configuration reports an invalid field and leaves the authored YAML intact

#### Scenario: Read a required member with fixed options

- **WHEN** a tag declares `state: {type: string, allowed-values: [todo, done]}` on `issue` with
  `requires: [issue.state]`
- **THEN** a new node carrying that tag requires one of those two strings, and the declaration can be inspected on older
  nodes without rewriting their stored fields

#### Scenario: Round-trip an explicit type beside an older declaration

- **GIVEN** project configuration declares `issue` without `base`
- **WHEN** a reader creates `bug` with base `#issue`, syncs and reopens the project
- **THEN** the definition of `bug` records `base: issue`, its inspector shows `#issue`, and the older declaration still
  resolves to `#system.tag`
- **AND** omitting a color permits the ordinary uncolored presentation

#### Scenario: Store a copy of a built-in declaration

- **WHEN** a reader copies a property with a host type onto a tag or node, including Color, Type, NodePath, Property or
  Dyn
- **THEN** the stored member retains the declared type and settings after reopening
- **AND** copying a declaration copies its metadata. Its local values use the ordinary member writer.

### Requirement: Preserve local contributions across formula evaluation and restoration

Ardent SHALL store direct local values in `fields` and explicit local absence in `owned-empty` where these records
apply. Evaluating a formula SHALL NOT write any contribution. Restoring a value SHALL remove its local field,
initialization link or absence marker without changing the declaration, other fields or the provider. The distinction
SHALL survive sync, anchor reconciliation, cache rebuild and reopen.

#### Scenario: Clear, restore and follow a provider

- **GIVEN** a tag and a node each inherit an optional priority of 3 through `replace(this)`
- **WHEN** both clear the priority, the provider changes to 5 and the reader syncs and reopens
- **THEN** both still have an absence marker and neither displays 5
- **WHEN** one stores zero and both use `@restore-value` before a cache rebuild and reopen
- **THEN** both display 5 and neither stores the priority key in `fields` or `owned-empty`
- **AND** later provider edits reach both receivers

#### Scenario: Preserve the input of an absent result

- **WHEN** a formula returns `null` for a stored zero and the reader syncs and reopens
- **THEN** the field still contains zero, no absence marker was added and the effective property is unset

### Requirement: Commit declaration edits with their affected uses

The host SHALL commit a rename, replacement, requirement or inheritance change and its affected records as one
recoverable edit. It SHALL preserve unrelated fields, reference identities and other declarations with the same label.
The durable `.pending-reorder.yaml` record SHALL use schema 1 and record under `writes` each affected config or tag view
path, its prior revision or absence, and its intended contents.

#### Scenario: Recover a replacement

- **GIVEN** an approved replacement covers the project configuration and several anchored view entries, including an
  orphaned entry for this declaration
- **WHEN** the process stops partway through publication and sync resumes after a cache rebuild
- **THEN** the picker and all affected saved uses agree after recovery and a second sync makes no further replacement
- **AND** a literal String that resembles a reference keeps its text and an unrelated reference keeps its target

#### Scenario: The affected uses change after preview

- **WHEN** another session adds a use, changes a target or writes a different choice before the reader confirms
- **THEN** the host reports that the preview is stale and preserves the other session's edit
- **AND** the reader can review the new effects before saving
- **WHEN** an external edit introduces a use in a previously unaffected tag view while the host stages a rename
- **THEN** the host detects the change before publishing the recovery record and preserves both the declaration and the
  external edit

#### Scenario: A local declaration loses its source during an edit

- **WHEN** a reader changes a node-local fixed choice and the source file changes while Ardent stages the edit
- **THEN** Ardent reports the stale edit and preserves the saved declaration and values

#### Scenario: Shared declarations keep their order

- **GIVEN** two tags share an ordered property mapping through a YAML alias
- **WHEN** a reader changes the allowed values on either tag
- **THEN** each tag keeps its property order and only the selected declaration changes

#### Scenario: An edit cannot be published

- **WHEN** the reader cancels, a value is invalid or an affected record cannot be read
- **THEN** the host preserves the saved declaration and values
- **WHEN** recovery encounters a competing edit to an affected record
- **THEN** it preserves that edit and reports the conflict

#### Scenario: Recover an interrupted requirement edit

- **WHEN** publication stops after saving a requirement but before all affected tag views are written
- **THEN** sync completes the approved edit exactly once when recorded revisions match
- **AND** a conflicting revision preserves the conflicting data and recovery record and identifies the file

## ADDED Requirements

### Requirement: Store local property requirements by identity

In schema 1, tag definitions and extensions SHALL accept `requires` as a list of qualified property names. Saving SHALL
preserve local contributions only and omit the former per-property Boolean. Ardent SHALL carry references through
renames and reject unresolved names without rewriting the files. A local list SHALL NOT mask a requirement supplied by a
provider.

#### Scenario: Save an inherited requirement

- **WHEN** `review` has base `issue` and locally requires `issue.priority`
- **THEN** `review` saves `requires: [issue.priority]` and `issue` remains unchanged
- **WHEN** the owner renames the property to `rank`
- **THEN** the saved requirement follows `issue.rank` and still applies after reopening

### Requirement: Read declarations with legacy required flags

Ardent SHALL read a legacy property’s `required: true` as a requirement on its declaring owner. False or omission SHALL
add none. A legacy node-local requirement SHALL stay on that node alone. Opening SHALL preserve authored records. Saving
the affected declaration SHALL migrate its flag to the owner's local list. Ardent SHALL report ambiguous mappings and
preserve the original files.

#### Scenario: Migrate a project and a node-local declaration

- **WHEN** a project member and a node-local member with the same short name both carry the old flag
- **THEN** each owner retains its independent requirement and value
- **WHEN** the reader saves both declarations
- **THEN** the tag definition and the node's tag view entry each hold their own `requires` list
- **AND** neither property writes the old flag and an action argument's `required` flag remains intact

### Requirement: Preserve individually owned initial values without copying the payload

For a bulk initialization Ardent SHALL store one typed value per declaration and chosen value in `initial-values` in the
project configuration. Each affected tag view entry SHALL link the qualified property to that record in `initialized`.
The link SHALL count as a local value and exclude a simultaneous direct value or explicit absence for the same key.
Links SHALL follow the anchored entries through moves, sync, cache rebuild and reopen.

#### Scenario: Preserve the original value across provider changes

- **WHEN** a new requirement initializes 100 issues with priority 5 across two files
- **THEN** one record holds the initial 5 and only those issues link to it
- **WHEN** the default changes to 7, a prototype supplies 9 and the project reopens after a cache rebuild
- **THEN** the original 100 still own 5 and a new inheritor sees 9

#### Scenario: Edit and restore independently

- **WHEN** one initialized issue saves 3 and another restores a valid inherited 9
- **THEN** the first owns 3, the second follows its provider and the remaining 98 keep 5
- **AND** removing the requirement leaves their values intact
- **WHEN** a later node receives the same node path as a removed issue without inheriting its anchor
- **THEN** it receives no initialization link from that issue

#### Scenario: Reject a broken initialization link

- **WHEN** a record is missing, belongs to another declaration or conflicts with an owned field or absence
- **THEN** Ardent names the file and property and preserves the invalid data for correction
