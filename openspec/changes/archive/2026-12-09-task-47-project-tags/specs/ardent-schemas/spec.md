# Ardent schemas delta

## MODIFIED Requirements

### Requirement: Custom tag declarations and stored values

A project tag definition SHALL accept a `type` tag ID, an optional six-digit `#RRGGBB` color and named, typed members.
Omitting `type` SHALL select `system.tag`. It MAY list contributing prototypes in `tags`. Entries SHALL store tag IDs in
`fields.tags` and values under declaration-qualified keys in `fields`. Ardent SHALL validate references and value types
and preserve invalid data for correction.

#### Scenario: Declare a member

- **WHEN** a project declares a member
- **THEN** it accepts the type alone or a mapping with `value-type`, optional `description` and optional
  `allowed-values` containing literals of that type
- **AND** the optional Boolean fields `inline` and `required` default to false and `show-when-empty` defaults to true

#### Scenario: Store a reference to a tag

- **WHEN** a project member declares `value-type: tag`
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

- **WHEN** a project uses the earlier `type` and `visible` member keys
- **THEN** Ardent reads them as `value-type` and `inline`
- **AND** tag and member descriptions live with their declarations, while an authored node description lives in its
  per-source entry as `system.root.description`

#### Scenario: An obsolete base key is present

- **WHEN** a project tag definition contains `base`
- **THEN** the configuration reports an invalid field and leaves the authored YAML intact

#### Scenario: Read a required member with fixed options

- **WHEN** a tag declares `state: {value-type: string, required: true, allowed-values: [todo, done]}`
- **THEN** a new node carrying that tag requires one of those two strings, and the declaration can be inspected on older
  nodes without rewriting their stored fields

#### Scenario: Round-trip an explicit type beside an older declaration

- **GIVEN** project configuration declares `issue` without `type`
- **WHEN** a reader creates `bug` with type `#issue`, syncs and reopens the project
- **THEN** the definition of `bug` records `type: issue`, its inspector shows `#issue`, and the older declaration still
  resolves to `#system.tag`
- **AND** omitting a color permits the ordinary uncolored presentation

#### Scenario: Store a copy of a built-in declaration

- **WHEN** a reader copies a property with a host type onto a tag or node, including Color, ValueType, NodePath,
  Property or Dyn
- **THEN** the stored member retains the declared type and settings after reopening
- **AND** copying a declaration copies its metadata. Its local values use the ordinary member writer.

### Requirement: Encode typed list declarations and values

Project config and local view declarations SHALL use schema 1 for a typed list declaration. The value type SHALL accept
`list<string>`, `list<boolean>`, `list<integer>`, `list<number>`, `list<tag>`, `list<reference>`, `list<action>`,
`list<argument>`, `list<node>` and `list<value>`. A supplied list value SHALL be a flat YAML sequence of items of the
declared type.

#### Scenario: Round-trip a typed list

- **WHEN** a reader saves a list containing repeated integers or String items containing commas
- **THEN** reopening restores the same sequence, item types and boundaries

#### Scenario: Copy an action list

- **WHEN** a reader copies `system.tag.actions` onto a node and saves action references on that copy
- **THEN** reopening restores its List<Action> declaration and the saved references in order
- **AND** the copy contributes no action grants
