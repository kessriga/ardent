## MODIFIED Requirements

### Requirement: Resolve source action permissions

Each tag SHALL declare the properties it grants under `set-property.allowed-properties` and the child types it grants
under `create-node.allowed-types`. The effective lists SHALL collect grants from the node's type, its additional tags
and their bases. Each distinct choice SHALL identify every declaring tag. Execution SHALL require plugin support and
permission on that node. An empty child requires an edit location from the plugin.

#### Scenario: Two tags grant the same action

- **WHEN** an inherent impl and an additional tag both grant creation of `rust.fn`
- **THEN** the effective list contains one `rust.fn` choice with both declaring tags and the Rust plugin's name argument

#### Scenario: A grant reaches an unsupported parent

- **WHEN** a project tag grants creation of `rust.fn` on a trait impl or a source-free derived child
- **THEN** the reader can inspect the grant, and direct submission fails with the source intact

#### Scenario: Return child with no written type

- **WHEN** a reader looks for a return child on a function with no annotation
- **THEN** the function has no such child or child-level grant

#### Scenario: Function with no written return type

- **WHEN** a function has no return annotation and the Rust plugin can locate its insertion point
- **THEN** the function offers `set-property return-type` through the grant on `rust.fn`
- **AND** a same-named property from an unrelated tag gains no permission

#### Scenario: Inspect the packaged format tags

- **WHEN** a reader inspects any Rust or Markdown tag's effective choices
- **THEN** the two lists account for every property and child type granted by that tag or its bases
- **AND** a declared field or structural child alone confers no permission to set it or create it

## ADDED Requirements

### Requirement: Inspect the properties of an action

An action SHALL inherit the properties of `#root` through `#action`. The common action properties SHALL include
`enabled` (Boolean), `granted-by` (tag references) and `arguments` (an ordered list of strings naming arguments). Every
action SHALL have type `#action`. Only `@set-property` SHALL expose `allowed-properties`, and only `@create-node` SHALL
expose `allowed-types`. The allowed lists SHALL reference qualified property declarations and child type tags
respectively.

#### Scenario: Inspect inherited and local grants on a Rust function

- **WHEN** the reader inspects `set-property` on a Rust function
- **THEN** its properties include its root name and type, common action properties and `allowed-properties`
- **AND** the choices identify `root.name` from `#root`, `rust.vis-item.visibility` from `#rust.vis-item` and
  `rust.fn.return-type` from `#rust.fn`

#### Scenario: Inspect an action with no arguments

- **WHEN** the reader inspects the properties of `delete-node`
- **THEN** its `arguments` value is an empty list
- **AND** its description explains that deletion removes the selected node and all its descendants from the source file,
  without separate `signature` or `scope` rows
