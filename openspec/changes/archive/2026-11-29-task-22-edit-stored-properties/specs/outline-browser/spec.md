# Spec Delta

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

- **WHEN** the reader opens the outline or consults the reader guide
- **THEN** the key hints and guide identify Tab for properties and Shift+Tab for switching panes

### Requirement: Leave the terminal usable

The browser SHALL show its navigation and exit keys. Pressing q SHALL exit from either screen except while typing a
property value, when q SHALL insert text. The command SHALL restore the terminal on quit, interruption, or a reported
terminal error.

#### Scenario: Quit from the outline

- **WHEN** the reader opens an outline and presses q
- **THEN** the command exits and the shell accepts and echoes input normally

## ADDED Requirements

### Requirement: Select a property row

With the outline focused, pressing `e` SHALL open the selected node’s inline properties and enter property editing mode.
The cursor SHALL start on the first row when present. Up and Down SHALL move among that node’s rows, including read-only
rows. Ardent SHALL draw read-only rows in gray and writable rows in the main text color. Esc SHALL return to outline
mode on the same node with its properties open.

#### Scenario: Select a deadline below a source property

- **WHEN** the reader presses `e` on a checkbox with hidden properties and an existing deadline
- **THEN** the cursor appears on the gray `checked` row and pressing `e` there leaves its value intact
- **AND** Down selects the deadline in the main text color and Esc returns to the checkbox

#### Scenario: Reuse open rows

- **WHEN** the reader uses Tab to show properties before pressing `e`
- **THEN** the rows stay open and the cursor selects the first row

#### Scenario: Enter on a node without rows

- **WHEN** the reader presses `e` on a node without inline properties
- **THEN** no row appears and Esc returns to the same node in outline mode

### Requirement: Edit the selected value

Pressing `e` on a writable row SHALL open a text editor containing its current stored value. Enter SHALL submit the
draft. A successful save SHALL show the new value immediately and return the cursor to the same row. Esc while typing
SHALL discard the draft and return to that row. If validation fails, Ardent SHALL show the plugin’s reason and keep the
draft available for correction.

#### Scenario: Correct a rejected value

- **WHEN** the reader submits an invalid deadline
- **THEN** the editor shows the reason and retains the text
- **AND** the reader can move the caret, delete and insert characters, and press Enter to save a valid date

#### Scenario: Cancel, then leave property editing mode

- **WHEN** the reader changes a deadline and presses Esc twice
- **THEN** the first Esc restores the displayed deadline with the row selected
- **AND** the second Esc selects the same outline node and leaves the document open
