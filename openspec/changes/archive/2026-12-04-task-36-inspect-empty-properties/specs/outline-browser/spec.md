## MODIFIED Requirements

### Requirement: Inspect all properties on the selected node

On a node, `p` SHALL select its type and list its properties. The full viewer SHALL show every declared property,
including missing and empty values, regardless of `inline` or `show-when-empty`. An inherited value SHALL appear once at
the top level and once under its first contributing tag, in type-then-assignment order. Both rows SHALL share the value
and edit target. Closing SHALL preserve selection, folds and source position.

#### Scenario: Inspect hidden properties with inline rows closed

- **WHEN** a reader opens properties on a node with a type-supplied value and an effective visibility default
- **THEN** the top-level list shows the supplied value and visibility default, and unfolding its type also shows both
- **AND** closing the viewer leaves the inline rows closed and the same node selected

#### Scenario: Inspect a node with no properties

- **WHEN** the reader opens the viewer on a node with only its type and visibility default
- **THEN** the type row can be unfolded to show the default and pressing the edit key on the type keeps the selection

#### Scenario: Trace the example checkbox's property order

- **WHEN** the reader opens properties on the checkbox tagged `urgent` and `review`
- **THEN** the type contributes its checkbox state, `urgent` contributes the shared issue priority, and `review`
  contributes its separately declared review priority
- **AND** the stored deadline remains available and an edit to one priority preserves the other

#### Scenario: Inspect from Source

- **WHEN** Source has focus and the reader presses `p`
- **THEN** the selected outline node’s property list opens and closing it returns to Source
- **AND** when hints are enabled, the focused pane shows the configured keys for inline properties, the property list
  and resize, by default `Tab properties · p property list · m resize`
- **AND** Tab toggles the node’s inline rows in Outline, or returns to a suspended inline draft

### Requirement: Unfold values in the property viewer

Right or `l` SHALL unfold a type or assigned tag to show its values and concrete children on this node. The declaration
catalog and extension permissions SHALL appear only in definition inspection. Left or `h` SHALL fold an open row or move
to its parent. A value in a group SHALL retain its declaration and edit target. An expandable row SHALL display one
arrow for its fold state. A leaf SHALL display one circle.

#### Scenario: Inspect the value of the type property

- **WHEN** a reader unfolds `type: rust.fn` on a public function
- **THEN** the viewer shows `visibility: pub`, the effective visibility of empty nodes and the function's contributed
  children
- **AND** pressing `p` on the type row opens the declaration of `root.type`

#### Scenario: Follow two applied tags

- **WHEN** a reader unfolds the assigned tags and selects `review` on a node with `review.reviewer` set to `Ada`
- **THEN** the viewer shows `reviewer: Ada` at the top level and under `review` once unfolded. Unset declarations supply
  an empty row in the viewer
- **AND** folding the list returns to one tags row without changing the selected outline node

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

- **WHEN** a reader opens `rust.fn.visibility properties` and sets `show-when-empty` to false
- **THEN** the inline list omits the row on functions without a written modifier and shows it on functions with one
- **AND** the full viewer keeps the visibility row, and a reader can fill it when the function grants that action

#### Scenario: Hide an empty property

- **WHEN** a project declaration has `show-when-empty: false`
- **THEN** the inline list omits unset values, empty strings and empty lists. Zero and false remain eligible for inline
  display
- **AND** the full viewer shows each declared property, and changing the display setting does not write a property value
