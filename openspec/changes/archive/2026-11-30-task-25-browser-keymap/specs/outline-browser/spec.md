# Browser navigation

## MODIFIED Requirements

### Requirement: Choose a tracked file

From any directory in a project, `ardent browse` SHALL sync on entry and show an explorer of tracked files grouped by
directory. Directories SHALL start collapsed and precede files among siblings, with each group sorted by name. Up and
Down SHALL move among visible entries. Enter SHALL toggle a directory or open a file at its file node. Right SHALL
expand a directory or select its first child. Left SHALL collapse an expanded directory or select the parent.

#### Scenario: Start in a subdirectory

- **WHEN** a reader runs `ardent browse` in `docs/` with tracked files `README.md` and `docs/guide.md` and a git-ignored
  `draft.md`
- **THEN** the explorer lists `docs` and `README.md`, and expanding `docs` reveals `guide.md`
- **AND** opening `guide.md` selects its file node and shows its immediate children and source

#### Scenario: Explore while reading

- **WHEN** a reader opens a file in a terminal at least 60 columns wide
- **THEN** the explorer stays on the left and the document pane displays the outline and the selected node's source
- **AND** Shift+Tab switches between Explorer and the last focused right pane without losing the reader's place
- **AND** moving the explorer selection or collapsing a directory leaves the open document visible
- **AND** Escape closes the open document and focuses the explorer

#### Scenario: Use a narrow terminal

- **WHEN** the terminal has fewer than 60 columns
- **THEN** Explorer uses the available width when focused
- **AND** focusing Outline or Source reveals the document at full width with its current split or minimized row
- **AND** widening the terminal restores the side-by-side layout with focus, selections and minimization intact

#### Scenario: Refresh independent selections

- **WHEN** sync updates the explorer while a different file is open
- **THEN** surviving explorer selections and directory folds keep their state, new directories start collapsed, and the
  open document refreshes by its own path
- **AND** removing the open file closes the document and focuses the explorer

#### Scenario: Redirected input or output

- **WHEN** standard input or output is redirected
- **THEN** the command reports that it requires an interactive terminal before starting sync

#### Scenario: Read project diagnostics

- **WHEN** the file list contains diagnostics that exceed the terminal width or height
- **THEN** the browser wraps their text and the reader can page through every message

#### Scenario: Empty project

- **WHEN** sync finds no tracked source files
- **THEN** the browser reports that the file list is empty and accepts the quit key

### Requirement: Distinguish outline and source panes

Explorer, Outline and Source SHALL each have a title and a border on all four sides when expanded and space permits.
Only the focused pane SHALL use the active border color. The minimized pane SHALL occupy one labeled row. At small
heights Ardent SHALL prioritize the focused content and keep navigation and paging usable.

#### Scenario: Read an outline

- **WHEN** a reader opens a document beside Explorer
- **THEN** the Outline title and border appear above the Source title and border, and the active border identifies
  Outline
- **AND** switching to Source changes the active border while the selected node stays marked

### Requirement: Select a property row

With the outline focused, pressing `e` SHALL open the selected node’s inline properties and enter property editing mode.
The cursor SHALL start on the first row when present. Up/k and Down/j SHALL move among that node’s rows by default,
including read-only rows. Ardent SHALL draw read-only rows in gray and writable rows in the main text color. Esc SHALL
return to outline mode on the same node with its properties open.

#### Scenario: Select a deadline below a source property

- **WHEN** the reader presses `e` on a checkbox with hidden properties and an existing deadline
- **THEN** the cursor appears on the gray `checked` row and pressing `e` there leaves its value intact
- **AND** `j` selects the deadline in the main text color and Esc returns to the checkbox

#### Scenario: Reuse open rows

- **WHEN** the reader uses Tab to show properties before pressing `e`
- **THEN** the rows stay open and the cursor selects the first row

#### Scenario: Enter on a node without rows

- **WHEN** the reader presses `e` on a node without inline properties
- **THEN** no row appears and Esc returns to the same node in outline mode

### Requirement: Edit the selected value

Pressing `e` on a writable row SHALL open a text editor containing its current stored value. Enter SHALL submit the
draft. A successful save SHALL show the new value immediately and return the cursor to the same row. In the standard
preset Esc SHALL discard the draft and return to that row. In the Vim preset Esc SHALL return Insert to Normal and
discard only from Normal. If validation fails, Ardent SHALL show the plugin’s reason and keep the draft available for
correction.

#### Scenario: Correct a rejected value

- **WHEN** the reader submits an invalid deadline
- **THEN** the editor shows the reason and retains the text
- **AND** the reader can move the caret, delete and insert characters, and press Enter to save a valid date

#### Scenario: Cancel, then leave property editing mode

- **WHEN** the reader changes a deadline in the standard preset and presses Esc twice
- **THEN** the first Esc restores the displayed deadline with the row selected
- **AND** the second Esc selects the same outline node and leaves the document open

### Requirement: Leave the terminal usable

The browser SHALL show its navigation and exit keys. Pressing q SHALL exit from any pane in navigation. With a value
editor active, q SHALL insert text in standard or Vim Insert mode and leave the draft intact in Vim Normal mode. The
command SHALL restore the terminal on quit, interruption, or a reported terminal error.

#### Scenario: Quit from the outline

- **WHEN** the reader opens an outline and presses q
- **THEN** the command exits and the shell accepts and echoes input normally

## ADDED Requirements

### Requirement: Move focus by direction

The browser SHALL default to Ctrl+h from either right pane to Explorer, Ctrl+l from Explorer to the last focused right
pane, Ctrl+j from Outline to Source and Ctrl+k from Source to Outline. Opening a file SHALL focus Outline. A direction
with no available target SHALL leave focus in place. Focus changes SHALL preserve the open file, selected node, reading
position, property row, draft, caret and editing mode.

#### Scenario: Return through Explorer

- **WHEN** a reader focuses Source with Ctrl+j, presses Ctrl+h, moves the Explorer selection and presses Ctrl+l
- **THEN** Source regains focus on the same open passage and character
- **AND** Ctrl+k returns to the original outline node

#### Scenario: Leave an edit temporarily

- **WHEN** a reader uses a pane focus shortcut while entering a deadline and then returns to Outline
- **THEN** the same draft, caret and editing mode resume and the shortcut has entered no text

### Requirement: Minimize the neighboring right pane

In Outline or Source navigation, `m` SHALL give the focused pane the available document height except for one row
bearing its neighbor's title and a minimized indicator. A second `m` SHALL restore the split. Moving focus directly into
the minimized pane SHALL restore the split before focusing it. Visiting Explorer SHALL preserve the arrangement.

#### Scenario: Read a long passage

- **WHEN** a reader presses `m` in Source, visits Explorer and returns with Ctrl+l
- **THEN** Source still has focus and Outline still occupies a single labeled row
- **AND** Ctrl+k expands Outline and restores the split with Outline focused

### Requirement: Fold the focused tree

In Explorer and Outline node navigation, Space SHALL toggle the selected branch without moving selection. On a leaf it
SHALL do nothing. The `z` action SHALL collapse every branch in that tree, including hidden descendants. If the
selection becomes hidden, its nearest visible ancestor SHALL become selected. Explorer folding SHALL preserve the open
document. Outline folds SHALL be independent of inline property visibility.

#### Scenario: Collapse nested directories

- **WHEN** the reader selects the open file `src/ui/render.rs` in Explorer and presses `z`
- **THEN** Explorer selects `src` and the open document still shows `render.rs`
- **AND** pressing Space reveals `ui` still collapsed

#### Scenario: Close every outline branch

- **WHEN** a reader selects a nested node in Outline and presses `z`
- **THEN** the nearest visible ancestor becomes selected and every branch below it is folded
- **AND** using Space twice on that ancestor opens and closes it without changing selection

### Requirement: Navigate by outline relationship

In Outline node navigation, `j` and `k` SHALL select the next and previous sibling. The `h` key SHALL select the parent
in one press. The `l` key SHALL open a collapsed node if needed and select its first child in one press. Movement SHALL
skip property rows and leave selection in place at a missing target.

#### Scenario: Follow a child, then a sibling

- **WHEN** a reader presses `l` on a folded parent with two children and presses `j` on its first child
- **THEN** the second child is selected even if the first child has descendants
- **AND** pressing `h` returns to the parent with its branch still open

### Requirement: Move a read-only source cursor

Source SHALL show its reading cursor when focused. The default `h`/`l` move one displayed character left/right. The
default `j`/`k` move down/up one displayed row, including within a wrapped source line. Ctrl+u/Ctrl+d SHALL move up/down
by half the usable Source height, rounded down to at least one row. Movement SHALL keep the cursor visible, stay inside
the selected passage and leave all source bytes intact.

#### Scenario: Read a wrapped line

- **WHEN** one source line wraps across three rows and a reader presses `j` on its first row
- **THEN** the cursor moves to the second row at the preferred display column or the nearest available character
- **AND** `k` moves back one displayed row and a resize keeps the current character in view

#### Scenario: Reach the passage boundary

- **WHEN** the reader presses Ctrl+d with fewer than half a pane of text remaining
- **THEN** the cursor stops on the final displayed row and another Ctrl+d leaves it there
- **AND** changing the selected node starts the new passage at its beginning

### Requirement: Use a fixed Vim preset for property values

The Vim preset SHALL open a value in Normal mode and indicate the active mode. Normal mode SHALL support word motions
`w`, `e` and `b`, insert commands `i`, `I`, `a` and `A`, and the change and delete operators `c` and `d` with those
motions. Enter SHALL submit in either mode. Esc from Insert SHALL preserve the draft. Esc from idle Normal SHALL discard
it. A rejected value SHALL remain available for correction.

#### Scenario: Insert at the intended position

- **WHEN** the reader chooses `i`, `I`, `a` or `A` in Normal mode
- **THEN** Insert starts before the cursor, at the first nonblank, after the cursor or at the end, respectively
- **AND** typing `m z` inserts those literal characters without resizing or folding

#### Scenario: Move across words

- **WHEN** a reader places the cursor on the first character of `pay bill`
- **THEN** `w` moves to the start of `bill`, `e` there moves to its end, and `b` returns to its start

#### Scenario: Change or delete a word

- **WHEN** the cursor is on the first character of `pay bill` and the reader types `dw`
- **THEN** the draft contains `bill` and the editor stays in Normal mode
- **AND** starting at the same position, `cw` enters Insert and leaves the space before `bill` intact

#### Scenario: Cancel an unfinished operator

- **WHEN** the reader types `d` or `c` in Normal mode and presses Esc before a motion
- **THEN** the pending operation clears and the draft stays open in Normal mode
