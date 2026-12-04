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
a disabled choice, SHALL identify its target, arguments and declaring tags.

#### Scenario: Inspect a reviewed Rust function

- **WHEN** a reader inspects `fn observe` with type `rust.fn` and an assigned `review` tag derived from `issue`
- **THEN** its root name and type precede the divider for `#rust.fn`, followed by the divider for `#review`
- **AND** the review group includes both `issue.priority` and `review.priority`
- **AND** the first and last groups have no outside divider

#### Scenario: Inspect the method’s available actions

- **WHEN** the reader expands the trait method’s actions
- **THEN** the allowed properties of `set-property` show `return-type` enabled and `visibility` disabled
- **AND** expanding `type: rust.fn → actions` on that method also shows both grants, their arguments and each action’s
  enabled value for the method
- **AND** expanding its children reveals the actual parameter list and body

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
