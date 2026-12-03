## MODIFIED Requirements

### Requirement: Select a property row

With the outline focused, Tab SHALL open inline properties and select the first displayed row. Up/k and Down/j SHALL
navigate that node’s property rows. Read-only rows SHALL appear gray and writable rows in the main text color. Esc SHALL
return to the same outline node with its properties open. Tab on an inline row SHALL collapse the list.

#### Scenario: Select a deadline below a source property

- **WHEN** the reader presses Tab on a checkbox with an existing deadline
- **THEN** the cursor selects the read-only `checked` row and `j` selects the writable deadline

#### Scenario: Keep navigating on a node without inline rows

- **WHEN** a reader presses Tab on a node without inline properties
- **THEN** the node stays selected and the next outline navigation key works immediately

### Requirement: Toggle inline properties independently

With the outline focused, Tab SHALL toggle only the selected node’s inline properties. Each open node SHALL show one
indented `⚬ name: value` row per opted-in property directly below its label, before its children, even when its branch
is collapsed. In outline mode, node navigation SHALL skip property rows. The toggle SHALL preserve selection, source
preview scroll and child expansion.

#### Scenario: Compare two nodes

- **WHEN** the reader opens properties on one node, presses Esc, moves Down to the next visible node, and presses Tab
  again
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

## ADDED Requirements

### Requirement: Edit a source node with its primary action

On an outline node or a concrete child row, the edit binding SHALL open the current source value with the argument
editor declared by the applicable `edit-action`. The tag viewer SHALL identify that action. The action list SHALL
describe its argument editor. Nodes without an applicable action SHALL stay selected. A selected property row SHALL keep
its own edit behavior.

#### Scenario: Edit a parameter declaration

- **WHEN** a reader presses `e` on `count` in `mut count: u32`, replaces the name and saves
- **THEN** the browser selects the resulting parameter and preserves its modifier and type
- **AND** editing its `declared-type` row changes only the written type

#### Scenario: Fill an empty function body

- **WHEN** a reader selects the concrete `body` row inside a function’s property viewer and presses `e`
- **THEN** a multiline editor opens with its contents, including an empty draft for `{}`
- **AND** saving replaces only the contents inside the braces and restores the viewer
- **AND** an ordinary outline `body` row offers the same action

#### Scenario: Keep layout names fixed

- **WHEN** a reader presses `e` on the function’s `params` container or a receiver without a name edit
- **THEN** the browser keeps the selection and source intact
