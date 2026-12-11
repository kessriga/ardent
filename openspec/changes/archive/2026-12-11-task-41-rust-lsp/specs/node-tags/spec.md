## MODIFIED Requirements

### Requirement: Inspect the properties of an action

Every action SHALL have type `system.action` or inherit it transitively. The type of `system.action`, `system.tag`,
inherits `system.root`. Common action properties SHALL include Boolean `enabled`, tag references in `granted-by` and
ordered instances in `arguments`. The sole `create-node` argument, `child-type`, SHALL require one tag reference. The
`property` selector SHALL require one qualified property declaration reference. Both selectors SHALL expose choices in
`allowed-values`.

#### Scenario: Inspect a property inherited through the action's type and tags

- **WHEN** a reader inspects `@set-property`
- **THEN** the inspector shows `system.tag.final` through `@system.action` and `#system.tag`
- **AND** it shows property declarations reached through every entry in `tags` at each level, including optional entries
- **AND** multiple paths to the same qualified declaration produce one row

#### Scenario: Inspect inherited and local grants on a Rust function

- **WHEN** the reader inspects `set-property` on a Rust function
- **THEN** its properties include its root name and type, common action properties and the property selector with its
  allowed references
- **AND** the choices identify `system.root.name` from `#system.root`, `rust.vis-item.visibility` from `#rust.vis-item`
  and `rust.fn.return-type` from `#rust.fn`

#### Scenario: Inspect a move with several eligible placements

- **WHEN** a reader opens the properties of a move action
- **THEN** the inspector shows its grant, enabled state, target node path and argument declarations
- **AND** the action picker lists the eligible direction-and-sibling pairs

#### Scenario: Inspect an action with no arguments

- **WHEN** the reader inspects the properties of `delete-node`
- **THEN** its `arguments` value is an empty list
- **AND** its description explains that deletion removes the selected node and all its descendants from the source file,
  without separate `signature` or `scope` rows
