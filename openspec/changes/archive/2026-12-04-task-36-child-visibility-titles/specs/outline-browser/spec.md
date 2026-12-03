## MODIFIED Requirements

### Requirement: Identify the subject of property inspection

The property viewer SHALL title each level with the selected subject followed by `properties`. It SHALL display the node
label for a concrete node, `⁘` before a qualified property name and `#` before a tag name. Esc SHALL restore the
preceding selection without a breadcrumb on screen.

#### Scenario: Follow a property through two levels

- **WHEN** a reader inspects the type of a Rust function and then its tag definition
- **THEN** the respective titles are `⁘root.type properties` and `#rust.fn properties`
- **AND** returning restores the previous selection and folds

### Requirement: Edit inline visibility on a project-declared property

The browser SHALL allow the reader to edit the Boolean `inline` and `show-when-empty` fields when inspecting a property
declared in the project's tag definitions or tag extensions. It SHALL resolve inherited properties by their declaring
tag. The viewer SHALL allow a project override for a format property’s `show-when-empty`. The plugin owns the remaining
declaration fields.

#### Scenario: Show a project property inline

- **WHEN** the reader presses `p` on a project-declared property, selects `inline`, edits it to true and saves
- **THEN** the browser shows that property's existing values inline wherever the declaration applies, including after
  reopening the project
- **AND** the declaration retains its value type and other metadata and the stored node values are preserved

#### Scenario: Edit through a tag definition

- **WHEN** the reader inspects a tag using `t` and edits visibility on a member's declaration
- **THEN** the browser updates the same project declaration as it would through a node's property viewer
- **AND** other declarations with the same short name retain their own visibility

#### Scenario: Hide a property while inspecting it

- **WHEN** the reader changes `inline` to false
- **THEN** the browser removes the affected inline rows, keeps the property accessible in the full viewer and retains a
  valid selection

#### Scenario: Cancel or reject a draft

- **WHEN** the reader cancels, enters an invalid Boolean or saves after another edit has changed the declaration's
  visibility
- **THEN** the browser leaves the project configuration untouched by that draft and reports any validation or save
  conflict

#### Scenario: Change the presentation of a plugin property

- **WHEN** a reader opens `⁘rust.fn.visibility properties` and sets `show-when-empty` to false
- **THEN** the inline list omits the row on functions without a written modifier and shows it on functions with one
- **AND** the full viewer keeps the visibility row, and a reader can fill it when the function grants that action

#### Scenario: Hide an empty property

- **WHEN** a project declaration has `show-when-empty: false`
- **THEN** the inline list omits unset values, empty strings and empty lists. Zero and false remain eligible for inline
  display
- **AND** the full viewer shows each declared property, and changing the display setting does not write a property value

### Requirement: Edit defaults on a child in the tag catalog

In a tag definition’s `children` list, `p` on a named child SHALL open its property defaults. The title SHALL identify
the parent tag with `#`, followed by the child name. The editor SHALL show the effective Boolean for `show-when-empty`,
including the default inherited from the declared child type. Saving a field SHALL persist the value on that tag and
named child. Clearing a field SHALL remove its local default. Editing a stale field SHALL preserve the newer value and
report the conflict.

#### Scenario: Show empty function parameters from the tag definition

- **WHEN** the reader opens `#rust.fn properties`, expands `children`, selects `params`, presses `p` and saves
  `show-when-empty` as true
- **THEN** the empty parameter lists appear under matching functions with no explicit override, including after
  reopening the project
- **AND** Esc returns to the selected child

#### Scenario: Inspect and restore the inherited Boolean

- **WHEN** a reader opens `#rust.fn → generic-params properties` on a project with the bundled Rust defaults
- **THEN** the editor shows `show-when-empty: false`
- **AND** setting it to true shows empty generic parameter lists under matching functions that inherit this setting
- **AND** clearing the override shows false again and hides those empty lists
