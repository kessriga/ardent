# Context menu in the outline browser

## ADDED Requirements

### Requirement: Open a command menu for the selected target

The configurable `run_command` binding (default `>`) SHALL open a dropdown beside the selected outline node or concrete
property row, inline or in the property modal. It SHALL show only applicable commands for that target. The menu SHALL
left-align titles and subdued qualified command IDs in separate columns. Opening, filtering and navigating SHALL run no
command. Esc SHALL dismiss only the menu and preserve the underlying selection.

#### Scenario: Choose between a node and its property

- **GIVEN** a node permits creation and has a writable, populated DateTime property
- **WHEN** the reader presses `>` on the node
- **THEN** the menu offers Create (`>system.create`) and omits the date commands
- **WHEN** the reader dismisses the menu, selects the inline date and presses `>`
- **THEN** the menu offers Next date and Previous date and omits Create

#### Scenario: Align command names

- **WHEN** the menu shows Next date and Previous date
- **THEN** the titles start in the first column and both qualified command IDs start in the second column

#### Scenario: Preserve a personal outline binding

- **GIVEN** a reader already uses `>` for another outline action
- **WHEN** the browser loads the personal keymap
- **THEN** the existing action keeps that key and the reader can bind `outline.run_command` separately
- **AND** the property menu keeps its configured binding

#### Scenario: Dismiss the menu in the property modal

- **GIVEN** the selected property is near the bottom of the modal with room for the menu only above it
- **WHEN** the reader opens the menu
- **THEN** it opens above the property with the modal still visible
- **WHEN** the reader types a filter and presses Esc
- **THEN** the same property remains selected with its folds and scroll position intact
- **AND** the source and views remain unchanged

#### Scenario: No commands apply

- **WHEN** the reader opens the menu on a read-only date with no applicable commands
- **THEN** the message bar reports that no commands are available and the property stays selected
- **AND** the browser offers no commands from the owning node

### Requirement: Filter command titles and qualified IDs

The menu SHALL show the query and fuzzy-match its terms against command titles and qualified IDs, ignoring case. It
SHALL use the browser's dropdown ranking and visible row setting. Plain `j` and `k` SHALL enter text. Ctrl+j or Down
SHALL move to the next match and Ctrl+k or Up to the previous match. Backspace SHALL remove the last query character.
Enter with no match SHALL run nothing and leave the filter editable.

#### Scenario: Find a command outside the visible rows

- **GIVEN** the reader has set a limit of three rows and more than three commands apply
- **WHEN** the reader moves through the matches with Ctrl+j and Ctrl+k or Down and Up
- **THEN** the menu shows at most three rows, keeps the highlight visible and lets the reader reach every match
- **AND** the focused pane and underlying selection stay the same

#### Scenario: Filter in a narrow terminal

- **WHEN** a reader types a query longer than the message bar, including printable AltGr characters
- **THEN** the browser keeps the end of the query and the caret visible and hides hints that do not fit

#### Scenario: Correct a query

- **WHEN** the reader searches for `NEXT DATE` or `datetime.next` on a writable date
- **THEN** the menu highlights Next date (`>datetime.nextDate`)
- **WHEN** the reader appends `jk` so no command matches and presses Enter
- **THEN** the menu shows the query and no matches, and the date stays unchanged
- **AND** pressing Backspace twice restores the match

### Requirement: Run a command on the original selection

Enter SHALL invoke only the highlighted command through the command interface for the original node and, when
applicable, its qualified property. The browser SHALL preserve the command's input, review and permission checks.
Discovery SHALL remain cancellable and responsive to resize. The browser SHALL discard obsolete discovery results and
prevent a changed target from receiving the command.

#### Scenario: Start a node command

- **WHEN** the reader chooses Create on an impl that permits only `rust.fn`
- **THEN** the inline draft opens under that impl with the name field focused and the source unchanged
- **WHEN** the reader cancels the draft and chooses Rename on a declaration that offers it
- **THEN** the browser asks for the new name and requires approval of the preview before writing

#### Scenario: Choose a child type

- **WHEN** the reader chooses Create on a parent that permits several child types and selects one of them
- **THEN** the draft uses the selected command to validate the child type, preview the draft and approve the reviewed
  edit
- **AND** the host checks any fields discovered during preview against the candidate subtree

#### Scenario: Retry sync after a committed edit

- **GIVEN** a creation or move succeeded but the browser still reports a sync failure for the file
- **WHEN** the reader opens the menu on another node in that file
- **THEN** the menu omits Create and the direct Create child shortcut still retries sync

#### Scenario: Change one of two dates

- **GIVEN** the property modal shows both `⁘issue.due` and `⁘review.due` as writable dates
- **WHEN** the reader selects `⁘issue.due` with value `2028-02-28`, filters to Next date and presses Enter
- **THEN** only `⁘issue.due` changes to `2028-02-29` and the source stays unchanged

#### Scenario: Cancel a slow lookup

- **WHEN** the reader resizes the terminal and presses Esc while a server checks command availability
- **THEN** the browser redraws and returns control to the same selection without waiting for the server
- **AND** a late reply opens no menu and runs no command

#### Scenario: Refresh the target

- **WHEN** sync replaces the selected node or changes the selected property while the menu is loading or open
- **THEN** the browser discards obsolete choices and cannot apply them to the replacement
- **AND** pressing Enter on a stale choice leaves the source and views unchanged
