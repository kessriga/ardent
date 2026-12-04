## MODIFIED Requirements

### Requirement: Invoke source property actions from the outline

The inline and modal property editors SHALL issue the same revision-checked `set` action as the agent when the selected
source property has a grant and plugin support. An authorized reader SHALL be able to enter a missing return type or
visibility on a Rust function. An inapplicable source property SHALL remain read-only. The description of
`rust.fn.visibility` SHALL identify the visibility modifier written on the declaration.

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

#### Scenario: Understand trait visibility

- **WHEN** a reader inspects a method in a trait implementation
- **THEN** its visibility property is present and its inherited `set visibility` action has `enabled` set to false
- **AND** the type's action grants still include `set visibility`

## ADDED Requirements

### Requirement: Inspect properties by contributor

The instance property viewer SHALL show root values first and group other rows by contributor. Each subsequent group
SHALL begin with a labelled dotted divider. Dividers SHALL be outside keyboard selection. The viewer SHALL show the
concrete children and inherited actions of the selected node, including disabled ones, as expandable lists where entries
exist.

#### Scenario: Inspect a reviewed Rust function

- **WHEN** a reader inspects `fn observe` with type `rust.fn` and an assigned `review` tag derived from `issue`
- **THEN** its root name and type precede the divider for `#rust.fn`, followed by the divider for `#review`
- **AND** the review group includes both `issue.priority` and `review.priority`
- **AND** the first and last groups have no outside divider

#### Scenario: Inspect the method’s available actions

- **WHEN** the reader expands the trait method’s actions
- **THEN** the list shows `set return-type` enabled and `set visibility` disabled
- **AND** expanding its children reveals the actual parameter list and body
