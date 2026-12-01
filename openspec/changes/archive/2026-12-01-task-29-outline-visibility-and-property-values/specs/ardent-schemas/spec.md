## ADDED Requirements

### Requirement: Store visibility defaults and values

Project tag definitions and tag extensions MAY supply a Boolean `show-when-empty` default. A stored tag assignment MAY
supply `root.show-when-empty` under `fields` for its anchored node. Ardent SHALL validate the property as a Boolean and
preserve authored files when reporting an invalid value.

#### Scenario: Show empty parameter lists in one project

- **WHEN** a project sets `tag-extensions.rust.params.show-when-empty` to true
- **THEN** functions in that project show their empty parameter list while other Rust parts retain their visibility
  defaults
