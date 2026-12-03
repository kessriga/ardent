## MODIFIED Requirements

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

- **WHEN** `tag-extensions.rust.fn.property-overrides.visibility.show-when-empty` is false
- **THEN** empty `rust.fn.visibility` rows are hidden inline after reopening the project and remain accessible in the
  full viewer
- **AND** the plugin still owns the property, and source values, other properties and action grants are preserved
