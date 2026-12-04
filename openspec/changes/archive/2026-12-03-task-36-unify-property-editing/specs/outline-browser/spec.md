## REMOVED Requirements

### Requirement: Show the inspection path

**Reason**: Readers identify the subject from its title.

**Migration**: Esc returns to the preceding selection.

## MODIFIED Requirements

### Requirement: Inspect all properties on the selected node

On a node, `p` SHALL select its type and list its properties. Missing and empty values SHALL appear when
`show-when-empty` is true. An inherited value SHALL appear once at the top level and once under its first contributing
tag, in type-then-assignment order. Both rows SHALL share the value and edit target. Closing SHALL preserve selection,
folds and source position.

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
- **THEN** the viewer shows `reviewer: Ada` at the top level and under `review` once unfolded. Unset declarations with
  `show-when-empty: true` supply an empty row
- **AND** folding the list returns to one tags row without changing the selected outline node

### Requirement: Open a tag definition explicitly

The `properties.show_tag` action (default `t`) SHALL open the definition of the selected type or individual tag,
including tags with no values on the node. The definition SHALL show its description when present, extension
permissions, and declared properties and children. The children, properties and actions lists SHALL name their entries
directly. Esc SHALL restore the selection and folds.

#### Scenario: Switch between a value and its tag definition

- **WHEN** a reader presses `t` on the `review` tag
- **THEN** the definition shows which properties `review` declares, including declarations with no value on this node
- **AND** Esc restores the selected `review` row and its open or closed state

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
- **THEN** functions without a written modifier omit the row and functions with a written modifier show it
- **AND** the declaration remains accessible from the tag's properties list to restore the empty row

#### Scenario: Hide an empty property

- **WHEN** a project declaration has `show-when-empty: false`
- **THEN** an unset value or an empty string or list has no row, while zero and false remain visible
- **AND** changing the display setting does not write a property value

### Requirement: Invoke source property actions from the outline

The inline and modal property editors SHALL issue the same revision-checked `set` action as the agent when the selected
source property has a grant and plugin support. An authorized reader SHALL be able to enter a missing return type or
visibility on a Rust function. An inapplicable source property SHALL remain read-only.

#### Scenario: Set a hidden return child

- **WHEN** a reader inspects the available actions on a function with hidden empty parts
- **THEN** the return-type action targets the function itself and lists no descendant target

#### Scenario: Set an omitted return type

- **WHEN** a reader selects `fn reset` with no written return annotation and invokes `set return-type u32`
- **THEN** Ardent edits the function, syncs and shows its `return-type` property as `u32`
- **AND** other empty rows retain the reader's display settings

#### Scenario: Edit from either property list

- **WHEN** a reader selects an empty writable `return-type` row in the inline list or property viewer and submits `u32`
- **THEN** the set action produces `fn reset() -> u32 {}` and both lists reflect the written value
- **AND** if the observed revision changed, the host rejects the write and the editor reports the conflict

#### Scenario: Human and agent use the same permission

- **WHEN** the current target lacks either the tag grant or plugin support for a property edit
- **THEN** the outline omits that action and the project host rejects a direct request for it

## ADDED Requirements

### Requirement: Identify the subject of property inspection

The property viewer SHALL title each level with the selected subject followed by `properties`. It SHALL display the node
label, qualified property name or tag name as appropriate. Esc SHALL restore the preceding selection without a
breadcrumb on screen.

#### Scenario: Follow a property through two levels

- **WHEN** a reader inspects the type of a Rust function and then its tag definition
- **THEN** the respective titles are `root.type properties` and `rust.fn properties`
- **AND** returning restores the previous selection and folds
