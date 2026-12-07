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

#### Scenario: Rename selected and unselected targets

- **GIVEN** a project property offers Ada and Grace as fixed Reference choices and a node selects Ada
- **WHEN** the enclosing source file moves and the reader rebuilds the cache
- **THEN** both choices point to their nodes in the new file, in their original order
- **AND** tag fields, named child defaults and the selected node value that pointed to Ada use her new path

#### Scenario: Reorder siblings with identical content

- **WHEN** an Ardent action moves two siblings with identical fingerprints and verifies their new positions
- **THEN** references in project configuration and view entries continue to point to their original siblings
