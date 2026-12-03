## MODIFIED Requirements

### Requirement: Leave the terminal usable

Only the focused Outline or Source pane SHALL show shortcuts at the bottom of its content. From Explorer, Source or an
outline node, q SHALL quit. From property navigation, q SHALL close all inspection levels and return to the same node
with its inline expansion preserved. In a value editor, q SHALL enter text in standard or Vim Insert mode and preserve
the draft in Vim Normal mode. Ardent SHALL restore the terminal on quit, interruption or a reported terminal error.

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
- **AND** hints wrap inside a narrow pane and leave at least one content row for reading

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

#### Scenario: Inspect from Source

- **WHEN** Source has focus and the reader presses `p`
- **THEN** the selected outline node’s property list opens and closing it returns to Source
- **AND** the focused pane shows the configured keys for inline properties, the property list and resize, by default
  `Tab properties · p property list · m resize`
- **AND** Tab toggles the node’s inline rows in Outline, or returns to a suspended inline draft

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
- **THEN** the window groups its configured primary bindings on the last content lines. The default footer reads
  `jk move · hl fold · p property · t tag · q/Esc close`
- **AND** during value entry it shows the active editor’s controls
- **AND** short windows give priority to property values and diagnostics

### Requirement: Show the inspection path

The property list title SHALL show the selected outline label followed by `properties`. Nested inspections SHALL show
the path from the node to the selected property directly below their title. When the path exceeds the available width,
the viewer SHALL indicate its depth and prioritize the most recent part of the path.

#### Scenario: Follow a property through two levels

- **WHEN** a reader inspects `review.priority` on `item.2`, then inspects its `value-type`
- **THEN** the path beneath the inspection title reads `item.2 › review.priority › value-type`
- **AND** pressing Esc removes the last segment and returns to the preceding list

### Requirement: Edit property definitions on the selected node

The browser SHALL show each configured formula, string and name in the node's inline properties. On a string property,
`e` SHALL open its unexpanded text in place. On a formula, `e` SHALL open its CEL source in a modal above the browser.
The browser SHALL center the formula editor, apply the configured property editing preset, and show editing shortcuts on
its last content line. Saving SHALL persist only that definition on that node and refresh its values. Canceling SHALL
discard the draft.

#### Scenario: Edit a heading name in place

- **WHEN** the reader presses `e` on the `name` row for the evening East ladder
- **THEN** the row shows its template with editable placeholders
- **AND** saving a different template changes the evening heading's display and leaves the morning heading's name intact

#### Scenario: Repair a formula

- **WHEN** a configured count has a CEL error and the reader presses `e` on its row
- **THEN** a floating editor opens with the formula that failed and only the property name in its title
- **AND** in Vim, the last content line shows `NORMAL` or `INSERT` before the shortcuts
- **AND** saving a valid formula refreshes its value and any name that uses it
