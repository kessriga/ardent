# Required declarations in project configuration

## MODIFIED Requirements

### Requirement: Custom tag declarations and stored values

Each project tag SHALL have implicit type `tag`, a six-digit `#RRGGBB` color and named, typed members. It MAY list
contributing prototypes in `tags`. Entries SHALL store tag IDs in `fields.tags` and values under declaration-qualified
keys in `fields`. Ardent SHALL validate references and value types and preserve invalid data for correction.

#### Scenario: Declare a member

- **WHEN** a project declares a member
- **THEN** it accepts the type alone or a mapping with `value-type`, optional `description` and optional
  `allowed-values` containing literals of that type
- **AND** the optional Boolean fields `inline` and `required` default to false and `show-when-empty` defaults to true

#### Scenario: Store a reference to a tag

- **WHEN** a project member declares `value-type: tag`
- **THEN** its value is a tag ID from the resolved catalog of built-in, project and format tags
- **AND** an explicit `allowed-values` list restricts that choice to the listed tags
- **AND** an attempt to write an unknown or disallowed tag fails and preserves the stored value

#### Scenario: Distinguish two stored priorities

- **WHEN** an anchored entry has `tags: [urgent, review]`, `issue.priority: 3` and `review.priority: 1` under `fields`,
  and both declarations specify integers
- **THEN** the browser reads both values for that node and saving review priority 2 changes only `review.priority`
- **AND** an unknown tag or a text value for an integer field produces a diagnostic naming the file and offending key or
  tag

#### Scenario: Read existing declarations and write descriptions

- **WHEN** a project uses the earlier `type` and `visible` member keys
- **THEN** Ardent reads them as `value-type` and `inline`
- **AND** tag and member descriptions live with their declarations, while an authored node description lives in its
  per-source entry as `root.description`

#### Scenario: An obsolete base key is present

- **WHEN** a project tag definition contains `base`
- **THEN** the configuration reports an invalid field and leaves the authored YAML intact

#### Scenario: Read a required member with fixed options

- **WHEN** a tag declares `state: {value-type: string, required: true, allowed-values: [todo, done]}`
- **THEN** a new node carrying that tag requires one of those two strings, and the declaration can be inspected on older
  nodes without rewriting their stored fields

### Requirement: Store tag child declarations and extension permissions

Project tag definitions SHALL accept an ordered list of nonblank child names and an optional Boolean `final`. Project
tags SHALL default to `final: false`. An extension SHALL preserve the owner’s identity, its contributing tags, its
permissions and its existing declarations. A final definition SHALL reject new properties and children and allow values
for declared properties, including `tags`.

#### Scenario: Assign an authored tag with a required child

- **WHEN** project config contains the following definition and an anchored `@tags.yaml` entry for a Rust function
  contains `fields: {tags: [review], review.reviewer: Ada}`

```yaml
tag-definitions:
  review:
    color: "#4477aa"
    children: [review]
    properties:
      reviewer: string
```

- **THEN** reopening the project after a cache rebuild restores the same child and reviewer value
- **AND** the config and entry suffice to reconstruct the empty child

#### Scenario: Extend a tag through project config

- **WHEN** `tag-extensions` contains `review: {children: [approval]}` and the definition has `final: false`
- **THEN** each node carrying `review` also has an `approval` child

#### Scenario: Read a project with the earlier extension flags

- **WHEN** a project uses the earlier child and property permissions
- **THEN** its definition is final if either permission disallows extension
- **AND** reading the project preserves the authored YAML

#### Scenario: Diagnose invalid additions

- **WHEN** an extension names an unknown tag, replaces an owned declaration, supplies a non-Boolean permission or adds a
  new property or child to a final definition
- **THEN** sync reports the invalid field and tag, preserves the authored YAML and leaves the addition unapplied

## ADDED Requirements

### Requirement: Declare a required tag application

A tag definition or extension MAY set its `tags` property to an ordered list of tag references. Each reference MAY use a
tag ID or specify a `tag` ID and its Boolean `required` flag. Required applications SHALL contribute their declarations
to instances of the declaring tag. Existing `tag-applications` entries SHALL remain readable.

#### Scenario: Require a tag on one type of node

- **WHEN** the extension on a Rust field declares `tags: [{tag: review, required: true}]`
- **THEN** a field inherits the requirements of `review` and another node type can use the same tag optionally

### Requirement: Record a pending source and tag view creation

Before publishing a creation that adds a tag view entry, Ardent SHALL persist a private versioned record in
`.ardent/.pending-create.yaml`. It SHALL name the relative source file, identify the original and approved revisions of
both files, and contain the exact new entries with their anchors, typed fields, IDs and creation times. A missing
original view SHALL be distinguishable from an existing view. The record SHALL survive removal of the derived cache.

#### Scenario: Recover with the original entry identity

- **WHEN** a pending creation's source and tag view both match the approved revisions
- **THEN** sync clears the record and preserves each new entry's ID, creation time and typed fields
