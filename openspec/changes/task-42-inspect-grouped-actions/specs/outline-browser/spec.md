## MODIFIED Requirements

### Requirement: Invoke source property actions from the outline

The inline and modal property editors SHALL issue the same revision-checked `set-property` action as the agent when the
selected source property has a grant and plugin support. An authorized reader SHALL be able to enter a missing return
type or visibility on a Rust function. An inapplicable source property SHALL remain read-only. The description of
`rust.vis-item.visibility` SHALL identify the visibility modifier written on the declaration.

#### Scenario: Set a hidden return child

- **WHEN** a reader inspects the available actions on a function with hidden empty parts
- **THEN** the return-type action targets the function itself and lists no descendant target

#### Scenario: Set an omitted return type

- **WHEN** a reader selects `fn reset` with no written return annotation and invokes `set-property return-type u32`
- **THEN** Ardent edits the function, syncs and shows its `return-type` property as `u32`
- **AND** other empty rows retain the reader's display settings

#### Scenario: Edit from either property list

- **WHEN** a reader selects an empty writable `return-type` row in the inline list or property viewer and submits `u32`
- **THEN** the `set-property` action produces `fn reset() -> u32 {}` and both lists reflect the written value
- **AND** if the observed revision changed, the host rejects the write and the editor reports the conflict

#### Scenario: Human and agent use the same permission

- **WHEN** the current target lacks either the tag grant or plugin support for a property edit
- **THEN** the outline cannot start that edit and the project host rejects a direct request for it

#### Scenario: Understand trait visibility

- **WHEN** a reader inspects a method in a trait implementation
- **THEN** its visibility property is present and its inherited `set-property visibility` action has `enabled` set to
  false
- **AND** the type's action grants still include `set-property visibility`

### Requirement: Inspect properties by contributor

The instance property viewer SHALL show root values first, then group rows by contributor. A labelled dotted divider
outside keyboard selection SHALL introduce each contributor. Children and actions SHALL unfold where entries exist. The
contributor section and the expanded type or assigned tag SHALL show the same contextual grants. Each choice, including
a disabled choice, SHALL identify its target, arguments and declaring tags. The `arguments` row SHALL list names in
order and unfold to show each argument’s available details.

#### Scenario: Inspect a reviewed Rust function

- **WHEN** a reader inspects `fn observe` with type `rust.fn` and an assigned `review` tag derived from `issue`
- **THEN** its root name and type precede the divider for `#rust.fn`, followed by the divider for `#review`
- **AND** the review group includes both `issue.priority` and `review.priority`
- **AND** the first and last groups have no outside divider

#### Scenario: Inspect the method’s available actions

- **WHEN** the reader expands the trait method’s actions
- **THEN** the allowed properties of `set-property` show `return-type` enabled and `visibility` disabled
- **AND** expanding `type: #rust.fn → actions` on that method also shows both grants, their arguments and each action’s
  enabled value for the method
- **AND** a choice with known parameter details shows its requirements and constraints under `arguments`, without a
  separate `signature` row
- **AND** expanding its children reveals the actual parameter list and body

### Requirement: Unfold values in the property viewer

Right or `l` SHALL unfold a type or assigned tag to show its values and concrete children on this node. The declaration
catalog and extension permissions SHALL appear only in definition inspection. Left or `h` SHALL fold an open row or move
to its parent. A value in a group SHALL retain its declaration and edit target. An expandable row SHALL display one
arrow for its fold state. A leaf SHALL display one circle. The type value and each entry in the unfolded tags list SHALL
display the tag name prefixed with `#`. Each list entry SHALL show only that tag reference.

#### Scenario: Inspect the value of the type property

- **WHEN** a reader unfolds `type: #rust.fn` on a public function
- **THEN** the viewer shows `visibility: pub`, the effective visibility of empty nodes and the function's contributed
  children
- **AND** pressing `p` on the type row opens the declaration of `root.type`

#### Scenario: Follow two applied tags

- **WHEN** a reader unfolds the assigned tags and selects the `#review` row on a node with `review.reviewer` set to
  `Ada`
- **THEN** the viewer shows `reviewer: Ada` at the top level and under `#review` once unfolded. Unset declarations
  supply an empty row in the viewer
- **AND** folding the list returns to one tags row without changing the selected outline node

### Requirement: Inspect children contributed by a node’s tags

When the reader unfolds a node's type or an assigned tag, the property viewer SHALL provide its concrete required
children under `children`. A matching child SHALL give access to its own type, property values and effective
`show-when-empty`, including when the outline hides it. Selection and source preview SHALL stay on the original node.

#### Scenario: Inspect an omitted Rust clause

- **WHEN** a reader follows `type: #rust.fn` through `children` to `where` on `fn ping() {}`
- **THEN** the child has type `rust.where` and its type group shows `show-when-empty: false`
- **AND** a project override for this child changes the displayed effective value

#### Scenario: Inspect a project contribution

- **WHEN** a function carries `review` and the reader follows that assigned tag to its source-less `review` child
- **THEN** the reader can inspect the child's type `root` and its own visibility value

#### Scenario: Match a child by its declared name

- **WHEN** the outline identifies a numbered group of direct siblings as satisfying a required name
- **THEN** the reader can distinguish those nodes by their numbered labels and inspect each one's properties
- **AND** a group whose members all have anonymous fallback labels does not satisfy the declaration

### Requirement: Distinguish declaration editors by their borders

Property viewers SHALL use cyan borders for concrete nodes, light blue for tag definitions, yellow for property
declarations and magenta for actions. A child-default editor SHALL use the tag-definition color. During an edit the
color SHALL reflect the definition being edited. The action list and property viewer SHALL prefix action references and
titles with `@`. An action’s `name` property SHALL show its plain name.

#### Scenario: Navigate between editing scopes

- **WHEN** a reader opens a function’s properties, inspects its tag, then inspects a property declaration
- **THEN** the border changes at each level and going back restores the previous color

#### Scenario: Follow an action from a tag

- **WHEN** a reader inspects `@set-property` in a tag’s action list
- **THEN** the action has a magenta border and the title `@set-property properties` and shows `name: set-property`
- **AND** going back restores the tag’s light blue border

## ADDED Requirements

### Requirement: Follow an action or an allowed reference in the property viewer

In the property viewer, the existing inspect command (default `p`) SHALL open the selected action's properties. On an
entry in `allowed-properties` it SHALL open the referenced property declaration. On an entry in `allowed-types` it SHALL
open the referenced tag declaration. Closing each nested viewer SHALL restore the row and folds from which the reader
opened it. Inspecting an entry SHALL leave source unchanged.

#### Scenario: Follow visibility through a function's action

- **WHEN** a reader presses `p` on `set-property`, unfolds `allowed-properties`, selects `visibility` and presses `p`
- **THEN** the viewer shows the declaration of `rust.vis-item.visibility`
- **AND** closing it selects `visibility` in the open list, and closing the action viewer selects `set-property`

#### Scenario: Follow the type of a permitted child

- **WHEN** the reader presses `p` on `rust.fn` in a Rust impl's `create-node.allowed-types`
- **THEN** the viewer opens the `#rust.fn` tag declaration and closing it returns to that choice
- **AND** this navigation opens no creation draft
