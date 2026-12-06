# Action properties

## MODIFIED Requirements

### Requirement: Inspect the properties of an action

Every action SHALL have type `#action`, whose type is `#tag` and whose ancestors include `#root`. Its common properties
SHALL include Boolean `enabled`, `granted-by` (tag references) and `arguments` (ordered argument instances). The sole
argument of `create-node`, `child-type`, SHALL be required and take one Tag reference. The required `property` selector
SHALL take one qualified property declaration reference. Each selector SHALL expose its choices in `allowed-values`.

#### Scenario: Inspect a property inherited through the action's type and tags

- **WHEN** a reader inspects `@set-property`
- **THEN** the inspector shows `tag.final` through `#action` and `#tag`
- **AND** it shows property declarations reached through every entry in `tags` at each level, including optional entries
- **AND** multiple paths to the same qualified declaration produce one row

#### Scenario: Inspect inherited and local grants on a Rust function

- **WHEN** the reader inspects `set-property` on a Rust function
- **THEN** its properties include its root name and type, common action properties and the property selector with its
  allowed references
- **AND** the choices identify `root.name` from `#root`, `rust.vis-item.visibility` from `#rust.vis-item` and
  `rust.fn.return-type` from `#rust.fn`

#### Scenario: Inspect a move with several eligible placements

- **WHEN** a reader opens the properties of a move action
- **THEN** the inspector shows its grant, enabled state, target node path and argument declarations
- **AND** the action picker lists the eligible direction-and-sibling pairs

#### Scenario: Inspect an action with no arguments

- **WHEN** the reader inspects the properties of `delete-node`
- **THEN** its `arguments` value is an empty list
- **AND** its description explains that deletion removes the selected node and all its descendants from the source file,
  without separate `signature` or `scope` rows

### Requirement: Describe entities and property declarations

The sole root `#root` SHALL declare an optional String property named `description`. Each entity owns its description. A
property declaration SHALL have immutable type `property`. The predefined `#property` SHALL have type `#tag` and declare
`value-type` and Boolean `inline`. The latter opts a property into inline display. The inherited `show-when-empty` flag
determines whether an inline property appears beneath the node when empty. The full property viewer SHALL show empty
properties.

#### Scenario: Describe a property inherited along two paths

- **WHEN** a node inherits a described integer priority from a common base through two tags
- **THEN** its priority declaration has type `property`, value type Integer and its own visibility and description
- **AND** the node's description and priority value remain independent from that declaration
