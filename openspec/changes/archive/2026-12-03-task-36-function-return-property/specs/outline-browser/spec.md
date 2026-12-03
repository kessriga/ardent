## MODIFIED Requirements

### Requirement: Omit empty rows from outline navigation

The browser SHALL omit an empty node when its effective `show-when-empty` value is false. A node with source content, an
assigned tag, an authored value other than the visibility control, or a visible child SHALL remain reachable. The tree
and its navigation actions SHALL use the same visible rows. Filtering SHALL preserve the underlying node paths,
references, computed inputs and source ranges.

#### Scenario: Navigate a function containing only a return type

- **WHEN** a reader unfolds a function with a written return type, empty parameter list and empty body
- **THEN** no part rows appear and the reader can inspect `return-type` on the function

#### Scenario: Reach a project contribution on an empty part

- **WHEN** a project tag on an otherwise empty `body` adds a visible child
- **THEN** the browser shows `body` and the reader can reach that child

### Requirement: Invoke source property actions from the outline

The outline SHALL expose a supported, granted property action to a reader with the same target, arguments and checks as
the agent. Selecting a function SHALL offer its `set return-type` action even when the signature omits the annotation. A
reader SHALL be able to set visibility on the function when it has no written modifier.

#### Scenario: Set a hidden return child

- **WHEN** a reader inspects the available actions on a function with hidden empty parts
- **THEN** the return-type action targets the function itself and lists no descendant target

#### Scenario: Set an omitted return type

- **WHEN** a reader selects `fn reset` with no written return annotation and invokes `set return-type u32`
- **THEN** Ardent edits the function, syncs and shows its `return-type` property as `u32`
- **AND** other empty rows retain the reader's display settings

#### Scenario: Human and agent use the same permission

- **WHEN** the current target lacks either the tag grant or plugin support for a property edit
- **THEN** the outline omits that action and the project host rejects a direct request for it
