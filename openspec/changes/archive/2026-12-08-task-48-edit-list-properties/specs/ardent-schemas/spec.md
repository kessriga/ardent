# Persist property edits

## ADDED Requirements

### Requirement: Preserve owned empty values across reopening

An entity SHALL retain ownership of a cleared property across reopening, anchor reconciliation and a cache rebuild.
Ardent SHALL write config and view schema 1. A record with owned empty values SHALL list distinct qualified keys under
`owned-empty` beside its fields. A populated field SHALL NOT also appear in that list.

#### Scenario: Reset a named child's Reference default

- **WHEN** a reader resets a named child's optional Tag or Reference default under `child-defaults`
- **THEN** the child's property key stores `""`, so it keeps no selection after its prototype changes

#### Scenario: An empty local value survives a move

- **GIVEN** a node clears an inherited optional Reference and its provider later changes the value
- **WHEN** sync reattaches the node's anchor after a rename, the cache is rebuilt and the project reopens
- **THEN** the node still has no selection and a newly constructed inheritor sees the new provider value

#### Scenario: Open a project from before list editing

- **WHEN** a reader opens an older project with a fixed empty list on a String property
- **THEN** a previously unlisted String can be saved
- **AND** opening the project alone preserves authored files

### Requirement: Commit declaration edits with their affected uses

The host SHALL commit a rename, replacement or inheritance change and its affected records as one recoverable edit. It
SHALL preserve unrelated fields, reference identities and other declarations with the same label. The durable
`.pending-reorder.yaml` record SHALL use schema 1 and record under `writes` each affected config or tag view path, its
prior revision or absence, and its intended contents.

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

### Requirement: Encode typed list declarations and values

Project config and local view declarations SHALL use schema 1 for a typed list declaration. The value type SHALL be
`list<string>`, `list<boolean>`, `list<integer>`, `list<number>`, `list<tag>` or `list<reference>`. A supplied list
value SHALL be a flat YAML sequence of items of the declared type.

#### Scenario: Round-trip a typed list

- **WHEN** a reader saves a list containing repeated integers or String items containing commas
- **THEN** reopening restores the same sequence, item types and boundaries

### Requirement: Store typed field values on a format tag extension

A schema 1 project SHALL accept qualified project property values in `fields` on a format tag under `tag-extensions`.
Type checks, ownership and prototype lookup SHALL follow the same rules as on a project-defined tag.

#### Scenario: Reopen a list supplied by a format tag extension

- **GIVEN** a format tag extension declares an integer list with fixed choices and supplies `[2, 1]` in `fields`
- **WHEN** the project is reopened
- **THEN** the tag and its inheriting nodes read the saved integers in order

### Requirement: Store configured integer value types in schema 1

An Integer declaration MAY store a mapping under `value-type` with an `integer` key and optional integer `min` and `max`
settings. A List of Integer MAY store the same item descriptor under `list`. Ardent SHALL write an unbounded type as
`integer` or `list<integer>` and preserve existing scalar and sequence values.

#### Scenario: Reopen a configured list declaration

- **GIVEN** a declaration has `value-type: {list: {integer: {min: 1, max: 5}}}`
- **WHEN** the reader clears max and reopens the project
- **THEN** the item type retains min 1 and has no upper bound
- **WHEN** the reader clears min too
- **THEN** the saved value type is `list<integer>`

## MODIFIED Requirements

### Requirement: Record a pending source and tag view creation

Before publishing a creation that adds a tag view entry, Ardent SHALL persist a private versioned record in
`.ardent/.pending-create.yaml`. It SHALL name the relative source file, identify the original and approved revisions of
both files, and contain the exact new entries with their anchors, typed fields, confirmed reference fingerprints, IDs
and creation times. A missing original view SHALL be distinguishable from an existing view. The record SHALL survive
removal of the derived cache.

#### Scenario: Recover with the original entry identity

- **WHEN** a pending creation's source and tag view both match the approved revisions
- **THEN** sync clears the record and preserves each new entry's ID, creation time and typed fields

#### Scenario: Recover a new reference after its target moves

- **WHEN** creation saves the source, stops before writing the tag view, and a referenced node moves before sync
- **THEN** sync uses the fingerprints in the schema 1 creation record to follow the target for each occurrence
- **AND** clearing the cache before recovery preserves the new entry’s identity and the order of its reference items
