## MODIFIED Requirements

### Requirement: Store visibility defaults and values

Project tag definitions and tag extensions MAY supply a Boolean `show-when-empty` default. A stored tag assignment MAY
supply `system.root.show-when-empty` under `fields` for its anchored node. Ardent SHALL validate the property as a
Boolean and preserve authored files when reporting an invalid value. A project MAY set `show-when-empty` on an
individual format property under the declaring tag's `property-overrides`. The override changes presentation even if the
tag forbids custom properties.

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
