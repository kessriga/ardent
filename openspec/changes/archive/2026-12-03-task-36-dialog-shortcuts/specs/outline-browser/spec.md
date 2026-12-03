## MODIFIED Requirements

### Requirement: Navigate and edit properties in the modal

The modal SHALL use the configured property list actions for previous, next and edit. Movement SHALL stop at the list
boundaries and keep the selected row visible. The modal SHALL distinguish writable and read-only rows as the inline list
does. Editing SHALL use the existing editor and validation for the selected property. Saving or discarding a draft SHALL
return to its row in the modal when the target still exists.

#### Scenario: Navigate a long list

- **WHEN** the reader uses Down or `j` to pass the last row that fits in the window
- **THEN** the next property is selected and visible, and Up or `k` returns to the previous row
- **AND** the outline selection and source reading position stay in place

#### Scenario: Keep a read-only property selected on refresh

- **WHEN** the reader selects a read-only property and a refresh inserts another row above it
- **THEN** the same property stays selected if it can still be identified
- **AND** an unchanged value keeps its page, while an updated value is shown from the start

#### Scenario: Read a long property

- **WHEN** the reader selects a scalar property whose name and value are wider than the modal
- **THEN** the selected row wraps so the reader can see its text
- **AND** if the text fills the modal, Page Down and Page Up reveal the rest and return to the start without moving the
  selection

#### Scenario: Use remapped property actions

- **WHEN** the reader uses a custom next-property binding and then a custom edit binding
- **THEN** the modal selects the next row and opens its editor if it is writable

#### Scenario: Respect the selected property's editor

- **WHEN** the reader presses the default edit key `e` on a source property
- **THEN** that row stays selected and no editor opens
- **AND** editing a configured formula opens its existing formula editor above the list

#### Scenario: Correct a rejected value

- **WHEN** a writable stored row's editor rejects a draft
- **THEN** the reader can see the reason and correct the draft even in a four-row terminal
- **AND** saving a valid replacement returns to the same modal row with its updated value

#### Scenario: Show a formula error once

- **WHEN** the formula editor rejects a draft opened from the property list
- **THEN** the reason appears once in the formula editor

#### Scenario: Select a list summary

- **WHEN** the selected property contains a list wider than the modal
- **THEN** its summary occupies one row and unfolding it reveals the individual entries

#### Scenario: Discover the property window controls

- **WHEN** a reader opens the property list or a nested inspection
- **THEN** the window groups its configured primary bindings above the breadcrumb. The default footer reads
  `jk move · hl fold · p property · t tag · q/Esc close`
- **AND** during value entry it shows the active editor’s controls
- **AND** short windows give priority to property values and diagnostics

### Requirement: Leave the terminal usable

Only the focused Outline or Source pane SHALL show shortcuts on its bottom border. From Explorer, Source or an outline
node, q SHALL quit. From property navigation, q SHALL close all inspection levels and return to the same node with its
inline expansion preserved. In a value editor, q SHALL enter text in standard or Vim Insert mode and preserve the draft
in Vim Normal mode. Ardent SHALL restore the terminal on quit, interruption or a reported terminal error.

#### Scenario: Quit from the outline

- **WHEN** the reader opens an outline and presses q
- **THEN** the command exits and the shell accepts and echoes input normally

#### Scenario: Close a nested property viewer

- **WHEN** a reader follows two property declarations from an inline row or the property modal, then presses q
- **THEN** the browser shows the same outline node and accepts outline navigation immediately

#### Scenario: Switch focus between panes

- **WHEN** the reader moves focus from Outline to Source
- **THEN** the outline hints disappear and Source shows its own configured shortcuts
- **AND** focusing Explorer or opening a modal hides both pane hints
- **AND** a narrow pane shows only complete hints that fit, preserving the height available for the outline or source
