## MODIFIED Requirements

### Requirement: Toggle inline properties independently

With the outline focused, Tab SHALL toggle only the selected node’s inline properties. Each open node SHALL show one
indented `⚬ name: value` row per opted-in property directly below its label, before its children, even when its branch
is collapsed. In outline mode, node navigation SHALL skip property rows. The toggle SHALL preserve selection, source
preview scroll and child expansion.

#### Scenario: Compare two nodes

- **WHEN** the reader opens properties on one node, moves Down to the next visible node, and presses Tab again
- **THEN** both nodes show their own properties and the preview shows the second node
- **AND** pressing Tab again hides only the second node’s rows

#### Scenario: Inspect an expanded branch

- **WHEN** the reader pages through the selected branch’s source and presses Tab
- **THEN** its properties appear before its first child, the child stays visible and the preview stays at the same
  passage
- **AND** Down selects the first child

#### Scenario: A node has only a range

- **WHEN** the reader presses Tab on a node with a byte range and no opted-in properties
- **THEN** the outline gains no rows and its selection stays in place

#### Scenario: Return from the explorer

- **WHEN** the reader presses Shift+Tab twice with properties open, in either terminal layout
- **THEN** the reader returns to the same node, open rows, branch expansion and preview position

#### Scenario: Discover the bindings

- **WHEN** the reader consults the reader guide
- **THEN** the guide identifies Tab for properties and Shift+Tab for switching panes

#### Scenario: Identify editable inline properties

- **WHEN** a node has at least one editable property that Tab can reveal
- **THEN** the subdued gray marker after its label and tags shows `▼` while its inline list is closed and `▲` while it
  is open
- **AND** nodes with only read-only or modal-only properties omit the marker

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
- **THEN** the window shows its configured navigation keys and close controls above the breadcrumb, and offers edit for
  a writable value
- **AND** during value entry it shows the active editor’s controls
- **AND** short windows give priority to property values and diagnostics
