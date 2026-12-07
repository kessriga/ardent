# Persist property edits

## ADDED Requirements

### Requirement: Preserve owned empty values across reopening

An entity SHALL retain ownership of a cleared property across reopening, anchor reconciliation and a cache rebuild.
Ardent SHALL read config and view schemas 1 and 2. A record with owned empty values SHALL use schema 2 and list distinct
qualified keys under `owned-empty` beside its fields. A populated field SHALL NOT also appear in that list.

#### Scenario: An empty local value survives a move

- **GIVEN** a node unsets an inherited optional property and its provider later changes the value
- **WHEN** sync reattaches the node's anchor after a rename, the cache is rebuilt and the project reopens
- **THEN** the node's value is still empty and a newly constructed inheritor sees the new provider value

#### Scenario: Open a project from before list editing

- **WHEN** a reader opens an older project with a fixed empty list on a String property
- **THEN** a previously unlisted String can be saved
- **AND** opening the project alone preserves authored files

### Requirement: Commit declaration edits with their affected uses

The host SHALL commit a rename, replacement or inheritance change and its affected records as one recoverable edit. It
SHALL preserve unrelated fields, reference identities and other declarations with the same label. The durable
`.pending-reorder.yaml` record SHALL use schema 6 and record each affected config or tag view path, its prior revision
or absence, and its intended contents.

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


#### Scenario: An edit cannot be published

- **WHEN** the reader cancels, a value is invalid or an affected record cannot be read
- **THEN** the host preserves the saved declaration and values
- **WHEN** recovery encounters a competing edit to an affected record
- **THEN** it preserves that edit and reports the conflict

### Requirement: Encode typed list declarations and values

Project config and local view declarations SHALL use schema 2 for a typed list declaration. The value type SHALL be
`list<string>`, `list<boolean>`, `list<integer>`, `list<number>`, `list<tag>` or `list<reference>`. A supplied list
value SHALL be a flat YAML sequence of items of the declared type.

#### Scenario: Round-trip a typed list

- **WHEN** a reader saves a list containing repeated integers or String items containing commas
- **THEN** reopening restores the same sequence, item types and boundaries
