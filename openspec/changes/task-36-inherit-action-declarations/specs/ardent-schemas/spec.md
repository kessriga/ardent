## MODIFIED Requirements

### Requirement: Custom tag declarations and stored values
Each project tag SHALL have implicit type `tag` and MAY list additional contributing prototypes in `tags`. It SHALL
declare a six-digit `#RRGGBB` color and each member's name and type. A member MAY give its type alone or a mapping with
`value-type`, an optional `description` and the optional Booleans `inline` (default false) and `show-when-empty`
(default true). Entries SHALL store tag IDs in `fields.tags` and member values under declaration-qualified keys in
`fields`. Ardent SHALL validate references and value types and preserve invalid user data for correction.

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

### Requirement: Store tag child declarations and extension permissions

Project `tag-definitions` SHALL accept an ordered `children` list of nonblank direct names and two optional Boolean
fields, `allow-custom-children` and `allow-custom-properties`. Both default to true for project definitions. Project
`tag-extensions` SHALL accept additions under an existing tag ID, checked against that tag’s permissions. An extension
SHALL preserve the owner’s identity, contributing tags, permissions and existing declarations.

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

- **WHEN** `tag-extensions` contains `review: {children: [approval]}` and the definition permits custom children
- **THEN** each node carrying `review` also has an `approval` child

#### Scenario: Diagnose invalid additions

- **WHEN** an extension names an unknown tag, attempts to replace an owned declaration, supplies a non-Boolean
  permission in a definition, or adds a member that its owner forbids
- **THEN** sync identifies the invalid field and tag, preserves the authored YAML and leaves the invalid addition
  unapplied

### Requirement: Store visibility defaults and values

Project tag definitions and tag extensions MAY supply a Boolean `show-when-empty` default. A stored tag assignment MAY
supply `root.show-when-empty` under `fields` for its anchored node. Ardent SHALL validate the property as a Boolean and
preserve authored files when reporting an invalid value. A project MAY set `show-when-empty` on an individual format
property under the declaring tag's `property-overrides`. The override changes presentation even if the tag forbids
custom properties.

#### Scenario: Show empty parameter lists in one project

- **WHEN** a project sets `tag-extensions.rust.params.show-when-empty` to true
- **THEN** functions in that project show their empty parameter list while other Rust parts retain their visibility
  defaults

#### Scenario: Override a plugin property in one project

- **WHEN** `tag-extensions.rust.vis-item.property-overrides.visibility.show-when-empty` is false
- **THEN** empty `rust.vis-item.visibility` rows are hidden inline after reopening the project and remain accessible in
  the full viewer
- **AND** the plugin still owns the property, and source values, other properties and action grants are preserved

## ADDED Requirements

### Requirement: Record candidates for an ambiguous action restriction

A stored `@tags` entry with disabled actions SHALL retain its original candidate node paths in
`disabled-action-candidates` when a complete sync resolves a move provisionally. The field SHALL contain unique paths in
sorted order and SHALL be omitted when empty. Sync SHALL clear it after confirmation.

#### Scenario: Change a candidate’s source before confirming a move

- **WHEN** a subsequent sync changes the provisional anchor’s fingerprint
- **THEN** the entry retains its original candidate paths across sync and cache removal
- **AND** a later node at a different path with the original fingerprint does not inherit the saved restriction
