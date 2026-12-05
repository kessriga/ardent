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
  previews a function with an outstanding `root.name` property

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
the ordered list `offered` identifying concrete offers, `granted-by` (tag references) and `arguments` (ordered argument
instances). The sole argument of `create-node`, `child-type`, SHALL be required and take one Tag reference. The required
`property` selector SHALL take one qualified property declaration reference. Each selector SHALL expose its choices
through its own `allowed-values`.

#### Scenario: Inspect inherited and local grants on a Rust function

- **WHEN** the reader inspects `set-property` on a Rust function
- **THEN** its properties include its root name and type, common action properties and the property selector with its
  allowed references
- **AND** the choices identify `root.name` from `#root`, `rust.vis-item.visibility` from `#rust.vis-item` and
  `rust.fn.return-type` from `#rust.fn`

#### Scenario: Inspect concrete offers

- **WHEN** an action has concrete offers for the selection
- **THEN** its `offered` property lists those offers and their targets
- **AND** inspecting the `#action` declaration shows both `offered` and `enabled`

#### Scenario: Inspect an action with no arguments

- **WHEN** the reader inspects the properties of `delete-node`
- **THEN** its `arguments` value is an empty list
- **AND** its description explains that deletion removes the selected node and all its descendants from the source file,
  without separate `signature` or `scope` rows

### Requirement: Permission to extend a tag

`#tag` SHALL declare a Boolean `final`. A final tag SHALL reject additional property and child declarations. Setting the
values of its declared properties SHALL remain possible. A tag referenced through its `tags` property SHALL retain
ownership of the declarations it contributes.

#### Scenario: Exercise the permissions separately

- **WHEN** an earlier project permits one kind of extension and forbids the other
- **THEN** its effective `final` value is true and attempts to add either kind of declaration fail

#### Scenario: Apply a project tag to a function

- **WHEN** a user applies `review` to a `rust.fn` node and supplies `review.reviewer` with the value `Ada`
- **THEN** the function retains its four named Rust children and also shows the declared `review` child and reviewer
  value
- **AND** adding that same child or property directly to the locked `rust.fn` definition produces a diagnostic

#### Scenario: Set tags on a final Rust field definition

- **WHEN** a project sets `tags` on final `rust.field` to require `review`
- **THEN** new fields receive the requirements of `review`, and the tag reference appears under `tags`
- **AND** an attempt to declare a new property directly on `rust.field` fails

## ADDED Requirements

### Requirement: Describe an argument with its own type

Each argument SHALL have type `#argument`, which extends `#root`. It SHALL inherit `name` and `description`, declare a
Boolean `required` flag and a `value-type`, and expose any applicable allowed values. The action SHALL own its
arguments.

#### Scenario: Inspect creation on an inline module

- **WHEN** a reader expands the arguments of `create-node` on an inline module
- **THEN** the only row is `child-type`, a required `#argument` with value type Tag
- **AND** its allowed values include the existing `#rust.fn` tag reference

### Requirement: Resolve required declarations on a prospective node

Property and tag-application declarations SHALL expose a Boolean `required`. Completed nodes SHALL satisfy their
required properties, tag applications and required descendants recursively. Required tag applications SHALL apply in
their declaring context. Valid default, intrinsic and derived values SHALL count. Required status alone SHALL grant no
permission to edit or create.

#### Scenario: Inherit a required name

- **WHEN** a node inherits `root.name`
- **THEN** it inherits the requirement for a name
- **AND** a named Rust function still requires a written identifier, while the format supplies a tuple field's name

#### Scenario: Require a tag in a particular context

- **WHEN** one declaration requires an applied tag whose property lacks a required value
- **THEN** preview includes that property on the affected draft node
- **AND** a different declaration can use the same tag optionally

### Requirement: Restrict an argument or property to typed values

A property or argument declaration SHALL support an optional `allowed-values` rule evaluated in its instance context.
Each entry SHALL be a value of the declared type. A reference SHALL identify its existing target. An omitted rule SHALL
impose no membership restriction. An empty result SHALL allow no selection.

#### Scenario: Describe the value of a selected property

- **WHEN** the action has a concrete property choice with a description
- **THEN** the `@set-property` value argument uses the description of that property's effective declaration
- **AND** the generic action and properties without descriptions use a description of the value argument itself

#### Scenario: A tag reference is the selected value

- **WHEN** a braced struct and a tuple struct both permit field creation
- **THEN** their child-type selectors both accept the same reference to `#rust.field`
- **AND** selecting it supplies exactly one tag value. Preview determines which properties of the prospective field need
  input.

#### Scenario: A literal retains its type

- **WHEN** a String property has allowed values `todo` and `done`
- **THEN** selecting `done` yields the string and submitting a string outside the set fails validation
