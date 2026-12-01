## MODIFIED Requirements

### Requirement: Inspect all properties on the selected node

On a node, `p` SHALL open the full list of supplied values with the immutable type selected. Unfolding a type or tag
SHALL also show the values it contributes. A shared inherited value SHALL have one top-level row and one grouped row
under its first contributing tag in type-then-assignment order. Both rows SHALL show and edit the same value. Closing
the viewer SHALL preserve the outline selection, folds and source reading position.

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
  no value row
- **AND** folding the list returns to one tags row without changing the selected outline node

### Requirement: Inspect children contributed by a node’s tags

When the reader unfolds a node's type or an assigned tag, the property viewer SHALL provide its concrete required
children under `children`. A matching child SHALL give access to its own type, property values and effective
`show-when-empty`, including when the outline hides it. Selection and source preview SHALL stay on the original node.

#### Scenario: Inspect an omitted Rust clause

- **WHEN** a reader follows `type: rust.fn` through `children` to `where` on `fn ping() {}`
- **THEN** the child has type `rust.where` and its type group shows `show-when-empty: false`
- **AND** a project override for this child changes the displayed effective value

#### Scenario: Inspect a project contribution

- **WHEN** a function carries `review` and the reader follows that assigned tag to its source-less `review` child
- **THEN** the reader can inspect the child's type `root` and its own visibility value

#### Scenario: Match a child by its declared name

- **WHEN** the outline identifies a numbered group of direct siblings as satisfying a required name
- **THEN** the reader can distinguish those nodes by their numbered labels and inspect each one's properties
- **AND** a group whose members all have anonymous fallback labels does not satisfy the declaration

## ADDED Requirements

### Requirement: Open a tag definition explicitly

The `properties.show_tag` action (default `t`) SHALL open the definition of the selected type or individual tag,
including tags with no values on the node. The definition SHALL show its description when present, extension
permissions, and declared properties and children. Esc SHALL restore the selection and folds.

#### Scenario: Switch between a value and its tag definition

- **WHEN** a reader presses `t` on the `review` tag
- **THEN** the definition shows which properties `review` declares, including declarations with no value on this node
- **AND** Esc restores the selected `review` row and its open or closed state
