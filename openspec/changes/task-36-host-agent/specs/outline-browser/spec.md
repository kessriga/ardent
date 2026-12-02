# Outline browser

## ADDED Requirements

### Requirement: Invoke source property actions from the outline

The outline SHALL expose a supported, granted property action to a reader with the same target, arguments and checks as
the agent. Selecting a function SHALL make its return-type action reachable even when its empty return row is hidden. A
reader SHALL be able to set visibility on the function when it has no written modifier.

#### Scenario: Set a hidden return child

- **WHEN** a reader selects `fn reset` with its empty return row hidden and invokes the return-type action with `u32`
- **THEN** Ardent applies the action to the function's `return` child, syncs and shows the written return annotation
- **AND** other empty rows retain the reader's display settings

#### Scenario: Human and agent use the same permission

- **WHEN** the current target lacks either the tag grant or plugin support for a property edit
- **THEN** the outline omits that action and the project host rejects a direct request for it
