## ADDED Requirements

### Requirement: Store a declaration on its owner

A tag declaration SHALL use the existing project tag definition or extension. A concrete node's `@tags.yaml` entry SHALL
accept an optional ordered `properties` mapping using the project member declaration grammar. A value for a local
declaration named `name` SHALL use `fields["@self.name"]` in that entry. Omitting the field SHALL preserve the
declaration. Existing entries without `properties` SHALL retain their meaning.

#### Scenario: An empty local property survives reopening

- **WHEN** a reader saves the string declaration `review-note` on a function and leaves its value unset
- **THEN** its anchored entry contains `properties: {review-note: string}` or the equivalent detailed declaration
- **AND** reopening the project shows the empty writable row without adding a tag to the function

#### Scenario: A local value shares a name with an inherited value

- **WHEN** the function stores its own priority as 3 and a review priority as 1
- **THEN** one entry can contain `properties: {priority: integer}`, `fields["@self.priority"]: 3` and
  `fields["review.priority"]: 1`
- **AND** assigning either value preserves the other, the anchor and unrelated fields

#### Scenario: Extend a project or plugin tag

- **WHEN** a reader adds a property on an eligible tag and reopens the project
- **THEN** its declaration and constraints come from project configuration and appear on nodes carrying that tag
  directly or transitively
- **AND** the installed plugin package and source files retain their original bytes

### Requirement: Supply project property values on a tag definition

Project `tag-definitions.<id>.fields` SHALL accept qualified, reachable project properties and enforce their declared
types and allowed values. Each value SHALL belong to the tag identified by `<id>`.

#### Scenario: Validate a project tag's field

- **WHEN** a project tag supplies a field for an undeclared property or stores a value outside its declaration
- **THEN** Ardent diagnoses the invalid configuration and preserves the project files

### Requirement: Validate declared types and allowed values

A detailed declaration SHALL accept Boolean `inherit-value` with true as the default. Readers SHALL be able to constrain
a property to fixed typed options or restrict reference choices by tag. Reference choices SHALL use the target's
effective type and tags, including inherited tags. The picker and the save operation SHALL enforce the same restriction
against current project data.

#### Scenario: Choose from fixed options

- **WHEN** a reader declares a string property with the options `todo` and `done` and reopens the project
- **THEN** the editor offers those choices in declaration order and an attempt to store `later` preserves the old value

#### Scenario: Restrict a reference by the target's tag

- **WHEN** a reference declaration restricts its targets to `review`, and candidates carry `review` directly, inherit it
  through another tag, or have no path to it
- **THEN** the first two targets are eligible and the unrelated target is excluded
- **AND** saving a candidate that has since lost its qualifying tag fails without changing stored data

#### Scenario: Save against an obsolete owner or declaration

- **WHEN** another session declares the same name on the same owner, closes the owner to additions, or removes the
  targeted node before a draft is saved
- **THEN** Ardent rejects the stale addition, identifies the conflict and preserves the other session's edits

### Requirement: Follow references in project configuration

Ardent SHALL track the targets of Reference values in tag fields, named child defaults and fixed choices. It SHALL use
the same path, fingerprint and resolution rules as references in view entries. Project `config.yaml` SHALL accept an
optional `refs` list containing those target records. A reader SHALL be able to change or remove an outgoing reference
by editing its marker. Sync SHALL preserve unrelated settings and comments.

#### Scenario: A previously resolved tag field loses its target

- **WHEN** a node referenced by a project tag field disappears outside Ardent and sync cannot reattach it
- **THEN** sync records an orphan and succeeds if the rest of the project is valid
- **AND** a newly entered reference to an unknown target still produces an error

#### Scenario: Preserve a selected fixed String

- **GIVEN** a project or node-local String property has the fixed choice `See @[people.md#Ada]`
- **WHEN** the reader selects that choice and then renames or deletes Ada
- **THEN** the selected String and its allowed choice keep their exact text
- **AND** Reference values and inline references in free text follow the target

#### Scenario: Rename selected and unselected targets

- **GIVEN** a project property offers Ada and Grace as fixed Reference choices and a node selects Ada
- **WHEN** the enclosing source file moves and the reader rebuilds the cache
- **THEN** both choices point to their nodes in the new file, in their original order
- **AND** tag fields, named child defaults and the selected node value that pointed to Ada use her new path

#### Scenario: Reorder siblings with identical content

- **WHEN** an Ardent action moves two siblings with identical fingerprints and verifies their new positions
- **THEN** references in project configuration and view entries continue to point to their original siblings

#### Scenario: Delete the first of three numbered items

- **GIVEN** project configuration and view entries refer to the second and third items
- **WHEN** an Ardent deletion removes the first item and verifies the survivors at positions one and two
- **THEN** the references follow the second and third items to those positions, even if they have identical content
- **AND** another sync preserves the updated paths

#### Scenario: A surviving node takes the path of a deleted node

- **GIVEN** a property offers two numbered siblings as fixed choices and a view entry refers to both
- **WHEN** an Ardent action deletes the first sibling and the second takes its path
- **THEN** the first choice, its saved values and any view anchors for that node retain the former path in a distinct
  orphan address even when both siblings have identical fingerprints
- **AND** the second choice and its saved values still resolve to the surviving node
- **AND** deleting another node at the same path produces a separate orphan
- **AND** clearing the cache and syncing preserves each identity

### Requirement: Recover saved references after a deletion

Before publishing a verified deletion that changes saved references, Ardent SHALL write a
`.ardent/.pending-reorder.yaml` record with the deletion ID, subtree root, referenced targets’ fingerprints, survivor
path changes and affected file revisions. Recovery SHALL finish interrupted updates with that same ID, even after the
derived cache is cleared. Deletions that do not change a tag view SHALL use schema 4.

#### Scenario: An interruption occurs during publication

- **GIVEN** Ardent has published the edited source and only some of the affected view files
- **WHEN** the reader clears the cache and runs sync
- **THEN** recovery finishes the remaining files with the recorded deletion ID
- **AND** another sync preserves the updated files

### Requirement: Recover tag views with their original fixed String declarations

When a verified move or deletion changes an `@tags.yaml` view, Ardent SHALL write a schema-5 journal. Its
`fixed-string-fields` list SHALL contain the qualified names of the project fixed String fields present in the affected
tag views, including an empty list when there are none. Recovery SHALL use that list and each view entry’s node-local
declarations to reproduce the recorded revision. Ardent SHALL continue to recover schema-1 through schema-4 journals
using their recorded revisions.

#### Scenario: A declaration changes after source publication

- **GIVEN** a fixed String and a Reference hold the same marker in a tag view
- **WHEN** a move or deletion is interrupted, the fixed String restriction is removed, and the reader clears the cache
  and runs sync
- **THEN** recovery preserves the String, updates the Reference and leaves the independent declaration edit intact
- **AND** a String that became fixed after the interruption follows the rules in effect when the action began

## MODIFIED Requirements

### Requirement: Link status

An anchor or `refs` item SHALL have status `confirmed`, `unconfirmed`, `orphan` or `deleted`. An orphan SHALL keep its
last known path and fingerprint for later resolution. After a verified deletion the stored reference SHALL keep its
fingerprint and use status `deleted`. Its path and inline markers SHALL use
`#deleted/<deletion-id>/<former canonical node path>`. Sync SHALL keep it detached from live nodes.

#### Scenario: Orphan in the Markdown example

- **WHEN** no node matches the anchor of entry `m3tz8e5kdp`
- **THEN** its anchor keeps `path: docs/spec.md#Glossary` and `fingerprint: 1c0d7e6a9b2f4053`, with `status: orphan`

#### Scenario: Identify a deletion across files

- **WHEN** references to the same deleted subtree appear in multiple files
- **THEN** each uses the same deletion ID of 32 lowercase hexadecimal digits

#### Scenario: Delete a target before its marker has been synced

- **WHEN** a reader writes a reference to a descendant and deletes its ancestor through Ardent before the next sync
- **THEN** the marker records the deletion and its reference record keeps the descendant's fingerprint from before the
  edit

### Requirement: Identify authored views affected by a pending reorder

Before changing authored data, a reorder SHALL write a private `.ardent/.pending-reorder.yaml` record with the relative
source path, its before and after hashes and file identities, old-to-new node paths, and both hashes of each affected
view or config file. Recovery SHALL survive removal of the derived cache.

#### Scenario: Recover without cached structures

- **WHEN** a process stops after moving positional siblings and the reader clears `.ardent/cache/` before running sync
- **THEN** sync uses the record and matching file revisions to finish the view updates and removes the record after
  successful publication
- **AND** if the source is byte-identical before and after the move, the persisted record identifies the approved
  permutation and records the same file identity for both revisions

#### Scenario: Choose the record schema for a reorder

- **WHEN** a reorder changes a tag view
- **THEN** the record uses schema 5
- **AND** when only other views or project configuration change, the record uses schema 3 if configuration changes and
  schema 2 otherwise

#### Scenario: An external replacement has the intended bytes

- **WHEN** another program replaces the source recorded in a schema-2 receipt with a different file containing the
  intended bytes before recovery
- **THEN** sync reports the source conflict and retains the receipt and authored views

#### Scenario: Recover a record from an earlier version

- **WHEN** a schema-1 record exists
- **THEN** sync uses its recorded content hashes to recover the pending reorder
