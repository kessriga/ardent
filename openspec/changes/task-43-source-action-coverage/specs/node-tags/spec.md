# Action arguments

## MODIFIED Requirements

### Requirement: Resolve source action permissions

Each tag SHALL declare the qualified child types it grants for creation and the qualified properties it grants for
editing. Each selector's allowed values SHALL resolve grants from the node's type, its additional tags and their bases.
Each distinct grant SHALL identify all declaring tags. Execution requires permission and plugin support on the target.
An empty child requires an edit location from the plugin.

#### Scenario: Two tags grant the same action

- **WHEN** an inherent impl and an additional tag both grant creation of `rust.fn`
- **THEN** the effective list contains one `rust.fn` choice with both declaring tags, and choosing it on the impl
  resolves the Rust plugin's name argument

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
- **THEN** the two selectors account for every property and child type granted by that tag or its bases
- **AND** a declared field or structural child alone confers no permission to set it or create it

### Requirement: Inspect the properties of an action

Every action SHALL have type `#action` and inherit from `#root`. Its common properties SHALL include Boolean `enabled`,
`granted-by` (tag references) and `arguments` (ordered argument instances). The required `child-type` argument SHALL
take one Tag reference. The required `property` selector SHALL take one qualified property declaration reference. Each
selector SHALL expose its choices through its own `allowed-values`.

#### Scenario: Inspect inherited and local grants on a Rust function

- **WHEN** the reader inspects `set-property` on a Rust function
- **THEN** its properties include its root name and type, common action properties and the property selector with its
  allowed references
- **AND** the choices identify `root.name` from `#root`, `rust.vis-item.visibility` from `#rust.vis-item` and
  `rust.fn.return-type` from `#rust.fn`

#### Scenario: Inspect an action with no arguments

- **WHEN** the reader inspects the properties of `delete-node`
- **THEN** its `arguments` value is an empty list
- **AND** its description explains that deletion removes the selected node and all its descendants from the source file,
  without separate `signature` or `scope` rows

## ADDED Requirements

### Requirement: Describe an argument with its own type

Each argument SHALL have type `#argument`, which extends `#root`. It SHALL inherit `name` and `description`, declare a
Boolean `required` flag and a `value-type`, and expose any applicable allowed values. Each action or contextual
signature SHALL own the arguments it introduces.

#### Scenario: Inspect a function name argument

- **WHEN** a reader inspects the `name` argument in the creation signature for `rust.fn` on an inline module
- **THEN** its type is `#argument`, its name is `name`, its description is “The name of the function”, its required flag
  is true and its value type is String
- **AND** the `name` argument of a named field can have its own description

### Requirement: Restrict an argument or property to typed values

A property or argument declaration SHALL support an optional `allowed-values` rule evaluated in its instance context.
Each entry SHALL be a value of the declared type. A reference SHALL identify its existing target. An omitted rule SHALL
impose no membership restriction. An empty result SHALL allow no selection.

#### Scenario: A tag reference is the selected value

- **WHEN** a braced struct and a tuple struct both permit field creation
- **THEN** their child-type selectors both accept the same reference to `#rust.field`
- **AND** selecting it supplies exactly one tag value. The selected parent's signature determines which trailing inputs
  the caller must supply.

#### Scenario: A literal retains its type

- **WHEN** a String property has allowed values `todo` and `done`
- **THEN** selecting `done` yields the string and submitting a string outside the set fails validation
