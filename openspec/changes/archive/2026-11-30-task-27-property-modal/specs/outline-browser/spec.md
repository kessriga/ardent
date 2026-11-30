# Outline browser changes

## ADDED Requirements

### Requirement: Inspect all properties on the selected node

In outline node navigation, the browser SHALL bind `p` by default to open a modal listing every property supplied for
the selected node, in the order supplied, including properties omitted inline. The modal SHALL show each name and value,
select the first row when present and indicate an empty list. Esc from the list SHALL restore outline focus on the same
node, preserving inline expansion, branch folds and the source reading position.

#### Scenario: Inspect hidden properties with inline rows closed

- **WHEN** the reader presses `p` on a node with one inline property and two non-inline properties
- **THEN** the modal shows all three rows in order and selects the first
- **AND** closing the modal leaves the inline rows closed and the same node selected

#### Scenario: Inspect a node with no properties

- **WHEN** the reader opens the modal on a node with no properties and presses the edit key
- **THEN** the modal shows an empty-list message and Esc returns to the node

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

- **WHEN** the reader selects a property whose name and value are wider than the modal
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
