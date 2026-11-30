# Tree navigation and pane appearance

## MODIFIED Requirements

### Requirement: Choose a tracked file

From any project directory, `ardent browse` SHALL sync and list tracked files by directory. Directories SHALL start
collapsed and sort before files, with each group sorted by name. By default, `j`/`k` SHALL select the next/previous
visible entry and `h`/`l` SHALL fold/unfold a directory in place. Arrows SHALL be unbound. Enter SHALL toggle a
directory or open a file at its file node.

#### Scenario: Identify the open file

- **WHEN** a reader moves the Explorer cursor away from the open file
- **THEN** the open file keeps its foreground color and the cursor row uses a different color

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
- **AND** focusing Outline or Source reveals the document at full width with its current split or minimized pane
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
Only the focused pane SHALL use the active border color. The minimized pane SHALL occupy a titled two-row border when
space permits. At small heights Ardent SHALL prioritize the focused content and keep navigation and paging usable.

#### Scenario: Read an outline

- **WHEN** a reader opens a document beside Explorer
- **THEN** the Outline title and border appear above the Source title and border, and the active border identifies
  Outline
- **AND** switching to Source changes the active border while the selected node stays marked

### Requirement: Minimize the neighboring right pane

In Outline or Source navigation, `m` SHALL give the focused pane the available document height except for a two-row
frame containing its neighbor’s title and minimized indicator. If space is tight, the focused pane SHALL retain at least
one content row. A second `m` SHALL restore the split. Moving focus directly into the minimized pane SHALL restore the
split before focusing it. Visiting Explorer SHALL preserve the arrangement.

#### Scenario: Read a long passage

- **WHEN** a reader presses `m` in Source, visits Explorer and returns with Ctrl+l
- **THEN** Source still has focus and Outline still shows only its title and border
- **AND** Ctrl+k expands Outline and restores the split with Outline focused

### Requirement: Navigate by outline relationship

In Outline node navigation, `j` and `k` SHALL select the next and previous visible node across nesting levels, skipping
inline property rows. The `h` and `l` keys SHALL fold and unfold the selected branch in place. Repeating either action
or pressing it on a leaf SHALL preserve selection.

#### Scenario: Read through an expanded branch

- **WHEN** a reader presses `l` on a folded node and then presses `j`
- **THEN** the first child is selected and `k` returns to the parent
- **AND** after `h` folds the parent, `j` skips its hidden descendants

#### Scenario: Follow a child, then a sibling

- **WHEN** a reader unfolds a parent with two leaf children using `l` and presses `j` twice
- **THEN** the first press selects the first child and the second press selects its sibling
- **AND** pressing `h` on that leaf keeps it selected
