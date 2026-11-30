## MODIFIED Requirements

### Requirement: Leave the terminal usable

The browser SHALL omit the shortcut footer and give its rows to the panes. Pressing q SHALL exit from any pane in
navigation. With a value editor active, q SHALL insert text in standard or Vim Insert mode and leave the draft intact in
Vim Normal mode. The command SHALL restore the terminal on quit, interruption, or a reported terminal error.

#### Scenario: Quit from the outline

- **WHEN** the reader opens an outline and presses q
- **THEN** the command exits and the shell accepts and echoes input normally

### Requirement: Distinguish outline and source panes

Explorer, Outline and Source SHALL each have a title and a border on all four sides when expanded and space permits.
Each title SHALL follow one horizontal dash after the corner. Border color alone SHALL identify pane focus. A minimized
pane SHALL occupy one labeled horizontal line when space permits. At small heights Ardent SHALL prioritize the focused
content and keep navigation and paging usable.

#### Scenario: Read an outline

- **WHEN** a reader opens a document beside Explorer
- **THEN** the Outline title and border appear above the Source title and border, and the active border identifies
  Outline
- **AND** switching to Source changes the active border while the selected node stays marked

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

### Requirement: Minimize the neighboring right pane

In Outline or Source navigation, `m` SHALL give the focused pane the available document height except for one horizontal
border line containing its neighbor’s title and minimized indicator. If space is tight, the focused pane SHALL retain at
least one content row. A second `m` SHALL restore the split. Moving focus directly into the minimized pane SHALL restore
the split before focusing it. Visiting Explorer SHALL preserve the arrangement.

#### Scenario: Read a long passage

- **WHEN** a reader presses `m` in Source, visits Explorer and returns with Ctrl+l
- **THEN** Source still has focus and Outline still shows only its title and border
- **AND** Ctrl+k expands Outline and restores the split with Outline focused
