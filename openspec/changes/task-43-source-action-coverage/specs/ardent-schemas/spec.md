# Required declarations in project configuration

## MODIFIED Requirements

### Requirement: Custom tag declarations and stored values

Each project tag SHALL declare its bases, a six-digit `#RRGGBB` color and each member's name and type. A member MAY give
its type alone or a mapping with `value-type`, an optional `description` and the optional Booleans `inline` (default
false), `show-when-empty` (default true) and `required` (default false). A member MAY declare `allowed-values` as a list
of literals of its value type. Entries SHALL store tag IDs in `fields.tags` and member values under
declaration-qualified keys in `fields`. Ardent SHALL validate references and value types and preserve invalid user data
for correction.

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

#### Scenario: Read a required member with fixed options

- **WHEN** a tag declares `state: {value-type: string, required: true, allowed-values: [todo, done]}`
- **THEN** a new node carrying that tag requires one of those two strings, and the declaration can be inspected on older
  nodes without rewriting their stored fields

## ADDED Requirements

### Requirement: Declare a required tag application

A tag definition or extension MAY declare `tag-applications` as entries with a custom `tag` reference and a Boolean
`required`. Required applications SHALL contribute their effective declarations to instances of the declaring tag. An
omitted list SHALL preserve the existing tag assignment behavior.

#### Scenario: Require a tag on one type of node

- **WHEN** the extension on a Rust field declares `tag-applications: [{tag: review, required: true}]`
- **THEN** a field inherits the requirements of `review` and another node type can use the same tag optionally

### Requirement: Record a pending source and tag view creation

Before publishing a creation that adds a tag view entry, Ardent SHALL persist a private versioned record in
`.ardent/.pending-create.yaml`. It SHALL name the relative source file, identify the original and approved revisions of
both files, and contain the exact new entries with their anchors, typed fields, IDs and creation times. A missing
original view SHALL be distinguishable from an existing view. The record SHALL survive removal of the derived cache.

#### Scenario: Recover with the original entry identity

- **WHEN** a pending creation's source and tag view both match the approved revisions
- **THEN** sync clears the record and preserves each new entry's ID, creation time and typed fields
