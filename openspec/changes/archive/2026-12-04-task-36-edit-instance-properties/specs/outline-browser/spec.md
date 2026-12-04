## MODIFIED Requirements

### Requirement: Distinguishable property labels

Rows SHALL use the shortest unique suffix of each declaration path, down to its local name. Selection, refresh and saves
SHALL follow the declaration identity when labels change. The viewer SHALL allow edits to declared writable instance
properties, including fields without a stored value. It SHALL show their inherited values and keep the type and tag
assignments read-only.

#### Scenario: Two declarations share a name

- **WHEN** the reader inspects a node with `issue.priority` inherited along two paths and a separate `review.priority`
- **THEN** the editor shows exactly two priority rows labeled `issue.priority` and `review.priority`
- **AND** saving a new value for `review.priority` preserves `issue.priority` in the same entry

#### Scenario: Expand inherited tag properties inline

- **WHEN** a reader presses Tab on the example checkbox with both priorities declared `inline: true`
- **THEN** its inline rows show `issue.priority` and `review.priority` alongside its checkbox state and deadline
- **AND** a member declared without inline visibility remains available in the property modal

#### Scenario: A second route reaches the same declaration

- **WHEN** a node inherits only `issue.priority` through two tags
- **THEN** the editor shows one row labeled `priority`

#### Scenario: Write independent priorities on a reviewed trait method

- **WHEN** a reader fills the description and both empty priority rows on `fn observe #review`
- **THEN** the function retains each typed value and its existing reviewer after reopening
- **AND** a stale or invalid draft leaves the stored values intact

#### Scenario: Write the first property on an untagged node

- **WHEN** a reader saves a changed, valid description on a node with no tag entry
- **THEN** Ardent creates one entry for the node and preserves the source and other entries
- **AND** saving an unchanged draft leaves the tag file untouched

### Requirement: Invoke source property actions from the outline

The inline and modal property editors SHALL issue the same revision-checked `set` action as the agent when the selected
source property has a grant and plugin support. An authorized reader SHALL be able to enter a missing return type or
visibility on a Rust function. An inapplicable source property SHALL remain read-only. The declaration of
`rust.fn.visibility` SHALL explain which kinds of Rust functions can set their own visibility.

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

- **WHEN** the reader opens the visibility declaration from a method in a trait implementation
- **THEN** the description explains that methods in trait declarations and implementations inherit visibility
- **AND** free functions and inherent methods can set it

### Requirement: Edit a source node with its primary action

On an outline node, the edit binding SHALL open the current source value with the argument editor declared by the
applicable `edit-action`. The tag viewer SHALL identify that action. The action list SHALL describe its argument editor.
Nodes without an applicable action SHALL stay selected. A selected property row SHALL keep its own edit behavior.

#### Scenario: Edit a parameter declaration

- **WHEN** a reader presses `e` on `count` in `mut count: u32`, replaces the name and saves
- **THEN** the browser selects the resulting parameter and preserves its modifier and type
- **AND** editing its `declared-type` row changes only the written type

#### Scenario: Fill an empty function body

- **WHEN** a reader selects a visible `body` in the outline and presses `e`
- **THEN** a multiline editor opens with its contents, including an empty draft for `{}`
- **AND** saving replaces only the contents inside the braces

#### Scenario: Inspect a concrete child in the property viewer

- **WHEN** a reader presses the edit binding on a concrete child label inside a node's property viewer
- **THEN** the child stays selected, with its source intact
- **AND** the reader can expand the child and edit its writable properties
- **AND** setting `show-when-empty` to true on a hidden empty body reveals that body in the outline

#### Scenario: Keep layout names fixed

- **WHEN** a reader presses `e` on the function’s `params` container or a receiver without a name edit
- **THEN** the browser keeps the selection and source intact
