# Direct sibling movement

## ADDED Requirements

### Requirement: Move the selected subtree from the outline

The outline SHALL provide configurable commands for moving the selected subtree immediately after its next sibling or
before its previous sibling. The defaults SHALL be `Alt+j` and `Alt+k` respectively. A keypress SHALL submit the
permitted action directly without an action window or approval prompt, and successful sync SHALL reveal and select the
moved node at its resulting node path.

#### Scenario: Repeated moves with an expanded subtree

- **WHEN** a reader presses `Alt+j` twice on an expanded node with two following siblings
- **THEN** each press moves the entire subtree past one sibling, the cursor continues to identify that subtree after
  each sync, and neither press opens a dialog
- **AND** expanded rows follow their original nodes, including displaced siblings and descendants

#### Scenario: No sibling in the requested direction

- **WHEN** the reader presses `Alt+k` on the first sibling or `Alt+j` on the last sibling
- **THEN** the source and selection stay unchanged and no dialog opens

#### Scenario: Neighbor exists but placement is unavailable

- **WHEN** a shortcut would violate a grant or change the parsed parent of a node
- **THEN** the outline reports the unavailable move and keeps the source and selection intact

#### Scenario: Customize movement independently of navigation

- **WHEN** a reader rebinds the reorder commands and uses the configured keys
- **THEN** the new keys perform the move and sibling navigation continues to change selection without editing source

#### Scenario: An open picker loses its target

- **WHEN** a refresh removes the file or changes the displayed action revision before the reader submits a placement
- **THEN** the picker asks the reader to reopen the action list and leaves the source intact

### Requirement: Preview a node path in one row

The property viewer and action picker SHALL display a collapsed node path on one row. If the path exceeds the available
width, the preview SHALL retain the visible prefix and end with `…`. Unfolding the row SHALL reveal the complete path.

#### Scenario: Select a move with a long path

- **WHEN** the reader selects a long node path in the property viewer or a placement in the move action picker
- **THEN** selection keeps the path on one row, unfolding reveals the rest, and folding restores the one-row preview
- **AND** choosing a placement uses its full node path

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

- **WHEN** the project reports diagnostics that exceed the terminal width or height
- **THEN** the message bar wraps their text and the reader can page through every message with Explorer focused

#### Scenario: Empty project

- **WHEN** sync finds no tracked source files
- **THEN** the browser reports that the file list is empty and accepts the quit key

### Requirement: Change the theme while browsing

On the next refresh after a selector or active theme file changes, the browser SHALL apply the resolved palette to both
panes and preserve the open document, selected node and scroll position. If the theme cannot load, the browser SHALL
show the diagnostic and keep the last usable palette, using built-in colors if none has loaded yet.

#### Scenario: Switch between saved themes

- **WHEN** the reader changes `theme: catppuccin` to `theme: daylight` while reading a function
- **THEN** the visible source and outline use the daylight colors at the same reading position

#### Scenario: Edit the active theme

- **WHEN** the reader saves a new source heading color in the selected theme file
- **THEN** the visible heading changes on refresh and the outline keeps its configured color

#### Scenario: Edit a theme during sync

- **WHEN** a project sync is waiting for the lock and the reader switches the selector or edits the selected theme file
- **THEN** the browser repaints the open document before the lock is released

#### Scenario: Correct a selector while reading

- **WHEN** a reader saves an invalid `theme` value in a configuration file while browsing
- **THEN** the message bar shows the configuration error and the document stays open at the same position
- **AND** edits to the previously selected palette leave the displayed colors unchanged while the selector is invalid
- **AND** project and watcher diagnostics remain available in the message bar
- **AND** correcting the selector clears the error and applies the selected palette

#### Scenario: Recover from an incomplete save

- **WHEN** the selected palette becomes invalid and the reader then saves a valid palette at the same path
- **THEN** the browser keeps its previous colors while showing the error, then applies the corrected colors and clears
  the error

### Requirement: Keep a message bar below the browser panes

The browser SHALL reserve a full-width message bar whenever the terminal has at least two rows. The bar SHALL show
operation progress, rejected actions, validation errors, file errors, project warnings and refresh failures. Explorer
SHALL show file and directory names and mark files with scan errors. Diagnostic text SHALL appear outside Explorer.

#### Scenario: An operation finishes

- **WHEN** the current operation finishes and no message remains
- **THEN** the empty bar stays visible below the panes
