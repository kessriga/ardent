# outline-browser Specification

## Purpose

The browser lets a reader choose a tracked source file, navigate its outline with the keyboard, and read the text that
belongs to a node.

## Requirements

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

### Requirement: Navigate the outline

Up and Down SHALL select the previous and next visible node in document order. Right SHALL expand a closed branch or
select the first child of an open branch. Left SHALL collapse an open branch or select the parent. The browser SHALL
also provide keys for the previous and next sibling, skipping descendants. A move without a destination SHALL keep the
selection.

#### Scenario: Expand a branch and select its child

- **WHEN** the reader presses Right twice on a collapsed heading with two children
- **THEN** the first press reveals its children and the second selects its first child
- **AND** Left from that leaf selects the heading, where another Left hides its children

#### Scenario: Skip an expanded sibling's children

- **WHEN** the reader uses next sibling on an expanded heading followed by another heading with the same parent
- **THEN** the second heading becomes selected
- **AND** previous sibling returns to the first heading

### Requirement: Read the selected source range

For a source-backed node, the browser SHALL display its half-open byte range from source bytes matching the structure’s
content hash. Selecting a child with no corresponding source SHALL leave the preview empty. The reader SHALL be able to
scroll a passage that exceeds the preview area. The browser SHALL render control characters in source text and labels
safely.

#### Scenario: Select one of two passages

- **WHEN** a reader selects a paragraph after a multibyte character in a file containing two paragraphs
- **THEN** the preview shows the selected paragraph from its first byte through the byte before its end, excluding the
  adjacent paragraph

#### Scenario: A source file no longer matches its structure

- **WHEN** a file has a syntax error and sync retained its last good structure
- **THEN** the browser identifies the file and reports the error, withholds its stale preview, and lets the reader open
  another tracked file
- **AND** the reader can page through the full diagnostic on a narrow terminal

#### Scenario: Select a project child after reading the function body

- **WHEN** a reader selects `body` and then the adjacent `review` child contributed by a project tag
- **THEN** the browser selects `review` and clears the source preview
- **AND** selecting `body` again restores its Rust source

### Requirement: Refresh after source changes

While the browser is open, it SHALL sync after external changes to tracked files and update the file list, outline, and
preview to reflect the result. A removed selection SHALL fall back to its file node, or to the file list if the file
disappeared.

#### Scenario: Edit a selected paragraph

- **WHEN** a reader changes a selected paragraph in an editor and the node path survives the sync
- **THEN** the browser keeps the paragraph selected and displays its new source text

#### Scenario: Restore a file or its read permission

- **WHEN** a reader replaces an open source file with different content of the same size and modification time
- **THEN** the browser checks its content and displays the updated outline and preview
- **AND** the browser detects a repair that preserves the stamp while the file’s scan error is on screen
- **AND** restoring read access to an unreadable tracked file lets the browser recover without another edit

#### Scenario: Change which files Git ignores

- **WHEN** an applicable Git ignore rule changes above the project root or in a nested Git worktree’s external exclude
  file
- **THEN** the browser updates the file list
- **AND** subsequent writes inside an ignored build directory do not trigger a sync

#### Scenario: Lose the project directory

- **WHEN** the open project's `.ardent/` directory disappears
- **THEN** the browser reports the error and leaves any enclosing project's cache untouched

#### Scenario: Remove an open file

- **WHEN** a reader removes the open source file and the browser receives the change
- **THEN** the browser returns to the file list and the removed path is absent

### Requirement: Leave the terminal usable

Navigation hints SHALL start hidden. When enabled, hints SHALL appear in the focused pane. From Explorer, Source or an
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

- **WHEN** the reader enables hints and moves focus from Outline to Source
- **THEN** the outline hints disappear and Source shows its own configured shortcuts
- **AND** focusing Explorer or opening a modal hides both pane hints
- **AND** hints wrap inside a narrow pane and leave at least one content row for reading

#### Scenario: Toggle shortcut hints across views

- **WHEN** the reader presses the configured hint key (default `?`) during navigation
- **THEN** hints toggle together for Outline, Source, property views and the action list for this browser session
- **AND** each visible hint line begins one cell inside the left content edge
- **AND** hidden hints reserve no content rows and typing `?` into a text field leaves the setting unchanged

### Requirement: Open the browser by default

Running `ardent` without arguments SHALL open the same terminal browser as `ardent browse`. Running `ardent --help`
SHALL print the command list and exit successfully.

#### Scenario: Open an initialized project

- **WHEN** a reader runs `ardent` in an initialized project in an interactive terminal
- **THEN** the browser opens the explorer

#### Scenario: Discover commands

- **WHEN** a reader runs `ardent --help` outside a project with redirected output
- **THEN** the output lists the init, sync and browse commands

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

### Requirement: Display sibling positions

The ordinary outline label SHALL include the one-based dotted position for every sibling in a repeated label group
across all formats. A singleton's ordinary label SHALL be its original label. The browser SHALL display the ordinary
label when no presentation rule applies and supply that same text as `$label` in a tag template.

#### Scenario: Read a nested list

- **WHEN** the reader expands a two-item list whose first item contains a one-item list
- **THEN** the outer list shows `item.1` and `item.2`, and the inner list shows `item.1` through its list-item
  presentation
- **AND** selecting each row shows the source for its node path

#### Scenario: Read repeated names

- **WHEN** two sibling headings are named Install and another is named Usage
- **THEN** the outline displays `Install.1`, `Install.2`, and `Usage` with the default presentation

### Requirement: Color outline labels by node kind

The browser SHALL use the resolved outline color for each node kind and SHALL mark the selected row with a visible `>`
independent of color.

#### Scenario: Move between node kinds

- **WHEN** a reader using the built-in palette moves from a Markdown heading to its paragraph
- **THEN** the two labels have distinct colors and the selection marker moves to the paragraph

#### Scenario: Two kinds share a color

- **WHEN** the reader sets the same color for headings and paragraphs and moves between them
- **THEN** both labels keep that color and only the selected row has the selection marker

### Requirement: Keep source styles aligned with the selected passage

The browser SHALL style the current source bytes with the matching format plugin's syntax categories. Selecting a node,
wrapping a line, resizing the pane or paging SHALL preserve the text, existing display substitutions and the style of
each displayed grapheme. Uncovered source SHALL use the plain style.

#### Scenario: Page through a wrapped passage

- **WHEN** a reader selects a child after a multibyte character, narrows the pane so a colored token wraps, and pages
  through the passage
- **THEN** each visible part of the token retains its style, adjacent plain characters retain theirs, and the text
  occupies the same cells as in the plain preview

#### Scenario: Refresh the open file

- **WHEN** an edit moves a colored token inside the selected node and the browser reloads the source
- **THEN** the highlight follows the token to its new position

### Requirement: Show available release plugin updates

On opening a project, the browser SHALL name installed release format plugins whose packages differ from the running
release and show the command `ardent update`. An available update SHALL allow normal browsing and successful exit. The
browser SHALL clear the notice when a refresh finds that all installed release packages match.

#### Scenario: A reader has an older build with the same plugin version

- **WHEN** a reader runs `ardent` with an installed Markdown component that differs from the bundled component
- **AND** the manifest version is identical and Rust is current
- **THEN** the browser names Markdown and shows `ardent update` without listing Rust as outdated

#### Scenario: A reader updates the project from another terminal

- **WHEN** a reader runs `ardent update` while the browser displays the notice
- **THEN** the next refresh clears the notice and the reader can continue browsing

#### Scenario: A reader opens a project with no eligible updates

- **WHEN** the reader runs `ardent browse` and each bundled plugin is either absent from the project or current
- **THEN** the browser shows no update notice

#### Scenario: A different release package cannot be checked

- **WHEN** one installed release plugin differs and the comparison fails for another
- **THEN** the browser shows the available update and names the failed comparison in its diagnostics

### Requirement: Apply source colors by syntax category

The browser SHALL use the resolved source color for each highlighted span and the plain style for uncovered text. It
SHALL apply the source and outline colors independently, using the active theme.

#### Scenario: Read a heading in both panes

- **WHEN** the reader selects a Markdown heading with different source and outline heading colors
- **THEN** the heading text in the source preview and its label in the outline each use their configured foreground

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

### Requirement: Select a property row

With the outline focused, Tab SHALL open inline properties and select the first displayed row. Up/k and Down/j SHALL
navigate that node’s property rows. Read-only rows SHALL appear gray and writable rows in the main text color. Esc SHALL
return to the same outline node with its properties open. Tab on an inline row SHALL collapse the list.

#### Scenario: Select a deadline below a source property

- **WHEN** the reader presses Tab on a checkbox with an existing deadline
- **THEN** the cursor selects the source property `checked` and `j` selects the writable deadline

#### Scenario: Keep navigating on a node without inline rows

- **WHEN** a reader presses Tab on a node without inline properties
- **THEN** the node stays selected and the next outline navigation key works immediately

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

In Outline or Source navigation, `m` SHALL give the focused pane the available document height except for one horizontal
border line containing its neighbor’s title and minimized indicator. If space is tight, the focused pane SHALL retain at
least one content row. A second `m` SHALL restore the split. Moving focus directly into the minimized pane SHALL restore
the split before focusing it. Visiting Explorer SHALL preserve the arrangement.

#### Scenario: Read a long passage

- **WHEN** a reader presses `m` in Source, visits Explorer and returns with Ctrl+l
- **THEN** Source still has focus and Outline still shows only its title and border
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

For text input, the Vim property editors SHALL open a blank field in Insert and a nonempty field in Normal. The editor
SHALL indicate the mode with a block cursor in Normal and a vertical bar in Insert. Normal SHALL support `w`, `e`, `b`,
`i`, `I`, `a`, `A`, `c`, `d`, `x` and `r` as described below. Enter SHALL submit in either mode and keep rejected values
editable. Esc SHALL leave Insert, cancel a pending command, or discard the draft from idle Normal.

#### Scenario: Append an integer or enter a name

- **WHEN** the reader presses `a` on an unrestricted integer list and types `42` followed by Enter
- **THEN** the browser appends the integer 42
- **AND** opening the saved item for editing starts in Normal mode
- **WHEN** the reader opens a new property declaration
- **THEN** its blank name field accepts typing immediately in Insert mode
- **AND** Esc returns to Normal with the typed name intact, and each new blank text field starts in Insert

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

#### Scenario: Correct one character

- **WHEN** a reader opens the text value `21` in Vim Normal mode and types `xr4`
- **THEN** the draft contains `4` and the block cursor rests on it
- **AND** pressing `i` shows a vertical bar before `4` and Esc restores the block cursor
- **AND** `x` and `r` operate on one grapheme and preserve line breaks
- **AND** pressing Esc after `r` leaves the text intact and the draft open in Normal mode

### Requirement: Format the outline row with a name template

The browser SHALL expand tag-supplied string templates once. Each placeholder SHALL refer to the ordinary label or a
property of the same node. It SHALL accept `$identifier`, braced names such as `${total-checked}`, and `$$` for a
literal dollar sign. A malformed placeholder or a missing value SHALL produce a diagnostic. When a presentation is
empty, the browser SHALL display the ordinary label.

#### Scenario: Follow progress without renaming a heading

- **WHEN** a project assigns a heading a tag with a label template `$label [${checked-count}/${task-count}]` and the
  counts are 3 and 5
- **THEN** the outline displays the heading followed by `[3/5]`
- **AND** checking another item updates the label at the same node path and keeps the source heading intact

#### Scenario: Read an empty section

- **WHEN** the same heading tag supplies counts of zero in an empty section
- **THEN** its template displays `[0/0]`

#### Scenario: Expand data once

- **WHEN** a node's ordinary label is `Install $HOME.2`, its `total-checked` is 3 and its template is
  `$label $$${total-checked}`
- **THEN** the outline displays `Install $HOME.2 $3`

#### Scenario: Limit the rendered name

- **WHEN** substitutions would expand the name beyond 64 KiB
- **THEN** the browser displays the ordinary label and reports the name length limit

#### Scenario: Recover from a misspelled property

- **WHEN** the template reads `$cheked_count` and that name has no value
- **THEN** the browser identifies the missing name and shows the ordinary label
- **AND** valid computed properties remain available under the node

### Requirement: Inspect all properties on the selected node

On a node, `p` SHALL select its base and list its properties. The full viewer SHALL show every declared property,
including missing and empty values, regardless of `inline` or `show-when-empty`. The viewer SHALL show each inherited
declaration once for this node, keeping its qualified identity and edit target. Closing SHALL preserve selection, folds
and source position.

#### Scenario: Inspect hidden properties with inline rows closed

- **WHEN** a reader opens properties on a node with a type-supplied value and an effective visibility default
- **THEN** the node's list shows the supplied value and effective visibility default
- **AND** closing the viewer leaves the inline rows closed and the same node selected

#### Scenario: Inspect a node with no properties

- **WHEN** the reader opens the viewer on a node with only its base and visibility default
- **THEN** unfolding the type shows its definition and pressing the edit key on the type keeps the selection

#### Scenario: Trace the example checkbox's property order

- **WHEN** the reader opens properties on the checkbox tagged `urgent` and `review`
- **THEN** the checkbox type supplies the checkbox state, `#urgent` shows `issue.priority` and `#review` shows
  `review.priority`
- **AND** `#markdown.task` supplies the stored `deadline` and inspecting the row opens the declaration
  `markdown.task.deadline`
- **AND** editing one priority preserves the other priority and the stored deadline

#### Scenario: Inspect from Source

- **WHEN** Source has focus and the reader presses `p`
- **THEN** the selected outline node’s property list opens and closing it returns to Source
- **AND** when hints are enabled, the focused pane shows the configured keys for inline properties, the property list
  and resize, by default `Tab properties · p property list · m resize`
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
- **THEN** the selected row stays on one line and ends with `...`. Inline, unselected and nested properties use the same
  truncation
- **AND** Page Down and Page Up reveal consecutive portions of the value on that row without moving the selection

#### Scenario: Use remapped property actions

- **WHEN** the reader uses a custom next-property binding and then a custom edit binding
- **THEN** the modal selects the next row and opens its editor if it is writable

#### Scenario: Respect the selected property's editor

- **WHEN** the reader presses the default edit key `e` on a calculated property
- **THEN** that row stays selected and no editor opens
- **AND** source-backed scalar properties with an edit grant open their declared editor

#### Scenario: Correct a rejected value

- **WHEN** a writable stored row's editor rejects a draft
- **THEN** the reader can see the reason and correct the draft even in a four-row terminal
- **AND** saving a valid replacement returns to the same modal row with its updated value

#### Scenario: Refresh the available actions after a property edit

- **WHEN** saving a property refreshes the selected node and the browser has already loaded its actions
- **THEN** the viewer keeps displaying those actions until discovery returns the current list
- **AND** saving or unsetting through a cached action waits for current availability

#### Scenario: Show a formula error once

- **WHEN** the selected node inherits a formula that reads a missing property
- **THEN** the inspector identifies the failed property and reports the error once
- **AND** the reader can still inspect an independent successful calculation

#### Scenario: Select a list summary

- **WHEN** the selected property contains a list wider than the modal
- **THEN** its summary occupies one row and unfolding it reveals the individual entries

#### Scenario: Discover the property window controls

- **WHEN** a reader opens the property list or a nested inspection with hints enabled
- **THEN** the footer shows the configured bindings for navigating, folding values, inspecting properties and tags,
  toggling one group or all groups, and closing the viewer
- **AND** during value entry it shows the active editor’s controls
- **AND** short windows give priority to property values and diagnostics

### Requirement: Colored additional tag labels

The browser SHALL append each additional tag once after the displayed node label in its own color, in assignment order.
It SHALL omit the type tag from the suffix. A node with no additional tags SHALL have no suffix. Suffixes SHALL preserve
the theme's node label color and the selection marker.

#### Scenario: Read two tags on a checkbox

- **WHEN** the example's second checkbox carries `[urgent, review]` in red and blue
- **THEN** the outline displays `item.2 #urgent #review` with a red `#urgent` and blue `#review`
- **AND** the first checkbox shows `item.1` and neither suffix includes `#markdown.checkbox`

### Requirement: Distinguishable property labels

Rows SHALL use the shortest unique suffix of each declaration path, down to its local name. Selection, refresh and saves
SHALL follow the declaration identity when labels change. The viewer SHALL allow edits to declared writable instance
properties, including fields without a stored value. It SHALL show their inherited values and keep the base and tag
assignments read-only.

#### Scenario: Two declarations share a name

- **WHEN** the reader inspects a node with `issue.priority` inherited along two paths and a separate `review.priority`
- **THEN** the editor shows exactly two priority rows labeled `issue.priority` and `review.priority`
- **AND** saving a new value for `review.priority` preserves `issue.priority` in the same entry

#### Scenario: Expand inherited tag properties inline

- **WHEN** a reader presses Tab on the example checkbox with both priorities declared `inline: true`
- **THEN** its inline rows show `issue.priority` and `review.priority` alongside its checkbox state and deadline
- **AND** a member declared without inline visibility remains available in the property modal

#### Scenario: A second route reaches the same declaration

- **WHEN** a node inherits only `issue.priority` through two tags
- **THEN** the editor shows one row labeled `priority`

#### Scenario: Write independent priorities on a reviewed trait method

- **WHEN** a reader fills the description and both empty priority rows on `fn observe #review`
- **THEN** the function retains each typed value and its existing reviewer after reopening
- **AND** a stale or invalid draft leaves the stored values intact

#### Scenario: Write the first property on an untagged node

- **WHEN** a reader saves a changed, valid description on a node with no tag entry
- **THEN** Ardent creates one entry for the node and preserves the source and other entries
- **AND** saving an unchanged draft leaves the tag file untouched

### Requirement: Inspect a selected property declaration

The show-properties action SHALL open the selected row's declaration from inline property selection or the property
modal. The inspector SHALL show the declaration's base, any description, its value type and inline visibility. Esc SHALL
restore the preceding selection. Repeated inspection SHALL terminate when it would revisit the same declaration.

#### Scenario: Inspect an inherited priority and return

- **WHEN** a reader selects review.priority, presses the show-properties key, and then presses Esc
- **THEN** they see its Integer declaration metadata and return to the same review.priority row
- **AND** inspection preserves the value on the node

### Requirement: Identify the subject of property inspection

The property viewer SHALL title each level with the selected subject followed by `properties`. It SHALL display the node
label for a concrete node, `⁘` before a qualified property name and `#` before a tag name. Esc SHALL restore the
preceding selection without a breadcrumb on screen.

#### Scenario: Follow a property through two levels

- **WHEN** a reader inspects the base of a Rust function and then its tag definition
- **THEN** the respective titles are `⁘system.root.base properties` and `#rust.fn properties`
- **AND** returning restores the previous selection and folds

### Requirement: Omit empty rows from outline navigation

The browser SHALL omit an empty node when its effective `show-when-empty` value is false. A node with source content, an
assigned tag, an authored value other than the visibility control, or a visible child SHALL remain reachable. The tree
and its navigation actions SHALL use the same visible rows. Filtering SHALL preserve the underlying node paths,
references, computed inputs and source ranges.

#### Scenario: Navigate a function containing only a return type

- **WHEN** a reader unfolds a function with a written return type, empty parameter list and empty body
- **THEN** no part rows appear and the reader can inspect `return-type` on the function

#### Scenario: Reach a project contribution on an empty part

- **WHEN** a project tag on an otherwise empty `body` adds a visible child
- **THEN** the browser shows `body` and the reader can reach that child

### Requirement: Unfold values in the property viewer

Right or `l` SHALL unfold a tag reference using the same definition, property order, values and edit targets as the `t`
key. The referenced definition SHALL be independent of the entity that contains the reference. Left or `h` SHALL fold
the row or select its parent. Foldable values SHALL show one state arrow and leaves one circle. Type values and
individual tag entries SHALL display `#` before the tag name. Each entry SHALL show only the tag reference.

#### Scenario: Compare a tag on two nodes

- **WHEN** a reader unfolds `base: #rust.fn` on a public function and on a private function
- **THEN** both show the same Rust function tag definition, including its action grants and declared children
- **AND** pressing `t` on either base row opens that same definition
- **AND** pressing `p` on the base row opens the declaration of `system.root.base`

#### Scenario: Follow an applied tag

- **WHEN** a reader unfolds `#review` in the tags list of a node with `review.reviewer` set to `Ada`
- **THEN** the unfolded rows show the definition of `#review`
- **AND** the node's own `#review` group shows `reviewer: Ada`
- **AND** folding the list returns to one tags row without changing the selected outline node

### Requirement: Inspect children contributed by a node’s tags

The `system.tag.children` property SHALL list the fixed children declared by a type or tag, including hidden children.
Pressing `p` on the list SHALL open its declaration. Pressing `p` on a child SHALL open its defaults in a tag definition
or its own properties on a concrete node. Esc SHALL return to that child in the list. Inspection SHALL preserve the
outline selection and source preview.

#### Scenario: Inspect an omitted Rust clause

- **WHEN** a reader opens `children → where` on `fn ping() {}`
- **THEN** the child has type `rust.where` and shows its effective `show-when-empty: false`
- **AND** a project override for this child changes the displayed effective value

#### Scenario: Inspect a project contribution

- **WHEN** a function carries `review` and the reader opens its fixed `review` child under `children`
- **THEN** the reader can inspect the child's type `system.node` and its own visibility value

#### Scenario: Inspect a struct with fields

- **WHEN** a reader inspects a struct with two fields that appear as ordinary outline children
- **THEN** its `children` row omits both fields and the outline still lists them

#### Scenario: Match a child by its declared name

- **WHEN** the outline identifies a numbered group of direct siblings as satisfying a required name
- **THEN** the reader can distinguish those nodes by their numbered labels and inspect each one's properties
- **AND** a group whose members all have anonymous fallback labels does not satisfy the declaration

### Requirement: Inspect the type of the selected entity

The `properties.show_tag` action SHALL follow a displayed tag reference. Otherwise it SHALL open the selected entity’s
base. Esc SHALL restore the selected row.

#### Scenario: Follow a property, action, argument or child to its type

- **WHEN** a reader presses `t` on an ordinary property, an action entry or an argument entry
- **THEN** the viewer opens `#system.property`, `@system.action` or `#system.argument`, respectively
- **AND** pressing `t` on a fixed child opens its node base
- **AND** pressing `t` on `base: #markdown.checkbox` opens `#markdown.checkbox`

### Requirement: Open a tag definition explicitly

The `properties.show_tag` action (default `t`) SHALL open the selected type or tag definition. The viewer SHALL list
each property directly and open its declaration with `p`. It SHALL display `properties` only when a plugin or user
declares a property with that name. Children and actions SHALL name their entries directly. Esc SHALL restore the
selection and folds.

#### Scenario: Inspect a user-defined property named properties

- **WHEN** a project tag named `review` declares a String property named `properties`
- **THEN** the inspector displays that property once and pressing `p` opens `review.properties`
- **AND** a tag without such a declaration has no `properties` summary row

#### Scenario: Switch between a value and its tag definition

- **WHEN** a reader presses `t` on the `review` tag
- **THEN** the definition shows which properties `review` declares, including declarations with no value on this node
- **AND** Esc restores the selected `review` row and its open or closed state

### Requirement: Display node source relative to its indentation

For every source-backed node, the Source pane SHALL omit from later physical lines up to the leading spaces and tabs
omitted before the start of its range. A delimited group with its matching closer on its own line SHALL use that line's
indentation. File previews SHALL keep their original indentation. Wrapping, highlights and cursor positions SHALL follow
the displayed text and its original bytes.

#### Scenario: Select a documented struct

- **WHEN** a reader selects `Gauge` in the Rust gauge example
- **THEN** the doc comment, attribute, declaration and closing brace start in the first column and the fields are four
  spaces further right

#### Scenario: Select a nested Markdown item

- **WHEN** a reader selects a bullet whose marker starts two spaces into a line and whose continuation lines start four
  spaces in
- **THEN** the marker starts at column zero and the continuation lines start at column two
- **AND** selecting the file shows the original indentation

#### Scenario: Select an inline range

- **WHEN** a selection starts after code on an indented line
- **THEN** the preceding code contributes no indentation
- **AND** indentation already inside the first line of the selected range stays visible

#### Scenario: Select a delimited group

- **WHEN** a range starts with an opening brace, bracket or parenthesis and ends with its matching delimiter on a line
  of its own
- **THEN** the closer aligns with the opener and the interior keeps its indentation relative to the closer
- **AND** soft wraps preserve leading spaces and cursor movement and highlights stay aligned

### Requirement: Edit inline visibility on a project-declared property

The browser SHALL allow the reader to edit the Boolean `inline` and `show-when-empty` fields when inspecting a property
declared in the project's tag definitions or tag extensions. It SHALL resolve inherited properties by their declaring
tag. The viewer SHALL allow a project override for a format property’s `show-when-empty`. The plugin owns the remaining
declaration fields.

#### Scenario: Show a project property inline

- **WHEN** the reader presses `p` on a project-declared property, selects `inline`, edits it to true and saves
- **THEN** the browser shows that property's existing values inline wherever the declaration applies, including after
  reopening the project
- **AND** the declaration retains its value type and other metadata and the stored node values are preserved

#### Scenario: Edit through a tag definition

- **WHEN** the reader inspects a tag using `t` and edits visibility on a member's declaration
- **THEN** the browser updates the same project declaration as it would through a node's property viewer
- **AND** other declarations with the same short name retain their own visibility

#### Scenario: Hide a property while inspecting it

- **WHEN** the reader changes `inline` to false
- **THEN** the browser removes the affected inline rows, keeps the property accessible in the full viewer and retains a
  valid selection

#### Scenario: Cancel or reject a draft

- **WHEN** the reader cancels, enters an invalid Boolean or saves after another edit has changed the declaration's
  visibility
- **THEN** the browser leaves the project configuration untouched by that draft and reports any validation or save
  conflict

#### Scenario: Change the presentation of a plugin property

- **WHEN** a reader opens `⁘rust.fn.visibility properties` and sets `show-when-empty` to false
- **THEN** the inline list omits the row on functions without a written modifier and shows it on functions with one
- **AND** the full viewer keeps the visibility row, and a reader can fill it when the function grants that action

#### Scenario: Hide an empty property

- **WHEN** a project declaration has `show-when-empty: false`
- **THEN** the inline list omits unset values, empty strings and empty lists. Zero and false remain eligible for inline
  display
- **AND** the full viewer shows each declared property, and changing the display setting does not write a property value

### Requirement: Edit tag presentation in the declaration viewer

The browser SHALL allow readers to edit descriptions on project-defined tags and properties, colors on project-defined
tags, and the empty-node default on a selected tag. It SHALL preserve project changes after reopening. The gauge example
SHALL show its assigned reviewer inline by default. The property list SHALL omit hints about declaration ownership and
the scope of edits.

#### Scenario: Write the first description

- **WHEN** a reader inspects a project tag or one of its declared properties and edits its empty description
- **THEN** the browser shows the saved text on the declaration, including when a derived tag supplies the property
- **AND** clearing the description leaves the declaration available for another edit

#### Scenario: Preview a tag color

- **WHEN** a reader edits the color on a project tag and enters a valid six-digit hex color
- **THEN** the viewer previews that color before saving, and saving updates the tag labels
- **AND** cancelling or attempting to save an invalid color leaves the saved color intact

#### Scenario: Override an inherited or format-provided empty-node default

- **WHEN** the reader inspects a tag's empty-node default
- **THEN** the viewer shows the effective Boolean in the selected row without a declaration hint below the list
- **AND** saving a new Boolean sets the selected tag's default in the project configuration and refreshes the outline
- **AND** the source file, installed format package and node-specific overrides retain their original contents

#### Scenario: Show the reviewer in the example

- **WHEN** the reader opens the gauge example and shows inline properties on the reviewed function
- **THEN** they see `reviewer: Ada` without editing any project settings

### Requirement: Use assigned colors for tag references

The browser SHALL use assigned tag colors for tag references in the outline and property viewer, including tag lists,
base tags and displayed owners of qualified properties. Selected and wrapped rows SHALL preserve these colors. Child
names SHALL use the row's base style in collapsed and expanded lists. Inline rows SHALL use their read-only or writable
base style as soon as the reader opens them with Tab.

#### Scenario: Follow a tag and its child

- **WHEN** a reader follows a colored tag from a node into its definition and inspects a child named for that tag
- **THEN** the tag uses its assigned color and the child name uses the ordinary row color in collapsed and expanded rows
- **AND** ordinary text with the same spelling retains the property's base style

#### Scenario: Read a Markdown checkbox inline

- **WHEN** a reader presses Tab on a Markdown checkbox
- **THEN** its source-backed `checked` field appears gray in the outline and when selected with `e` or opened with `p`
- **AND** a nearby writable property retains its writable style

### Requirement: Keep a message bar below the browser panes

The browser SHALL reserve a full-width message bar whenever the terminal has at least two rows. All error messages SHALL
appear only in this bar, including validation, plugin, action, agent, file and refresh failures. Dialogs SHALL keep the
bar visible. The bar SHALL also show operation progress and project warnings. Explorer SHALL show file and directory
names and mark files with scan errors.

#### Scenario: An operation finishes

- **WHEN** the current operation finishes and no message remains
- **THEN** the empty bar stays visible below the panes

#### Scenario: Correct an invalid integer bound

- **WHEN** the reader submits a minimum above the maximum in the property viewer
- **THEN** the message bar explains the error and the viewer keeps the bound selected for correction

#### Scenario: Read a failed agent run

- **WHEN** the error fills several pages and the dialog lists several pages of completed steps
- **THEN** Page Down reaches the end of the error and then the last completed step
- **AND** Page Up can return to the start of both

#### Scenario: Leave a node with a rejected action

- **WHEN** the reader selects another node
- **THEN** the message bar shows action diagnostics for the newly selected node

### Requirement: Create a child through an inline draft

By default, `o` SHALL open a temporary draft beneath a parent that permits creation. The draft SHALL select a sole type
automatically or offer permitted types in a dropdown at the selection. It SHALL preview the type and focus the first
outstanding property, if any. Completed drafts from `o`, the Actions list, the command menu and the message bar SHALL
use Rename’s Actions review. Only the displayed approval key SHALL write the edit.

#### Scenario: Name the function before committing the edit

- **WHEN** a reader invokes Create child on an inherent impl that permits only `rust.fn`
- **THEN** the draft appears under that impl with the name field focused
- **AND** typing `reset` and pressing Enter opens a folded `@create-node` step without writing the file
- **WHEN** the reader approves with the displayed key (normally `y`)
- **THEN** the browser submits the reviewed request once and selects the new child after sync

#### Scenario: Choose among permitted types

- **WHEN** several child types are permitted
- **THEN** the draft displays `child-type:` and aligns the dropdown with its value. The menu has a distinct background,
  a highlighted selection, one cell of horizontal padding, and no title or border.
- **AND** the reader can filter by typing, move with Ctrl+j/Ctrl+k or Down/Up, choose with Enter, and dismiss the menu
  with Escape

#### Scenario: Review the proposed child

- **WHEN** the reader unfolds a completed creation step
- **THEN** the review shows the child path, an expandable argument row and the same file and target groups as Rename
- **AND** unfolding the argument lists supplied values with the property viewer's circle glyph and qualified owner
  labels where needed
- **AND** the reader can open a multiline value in the text viewer
- **AND** Enter, a repeated approval key or a terminal too small to display the decision cannot approve the edit
- **WHEN** the reader rejects the edit or presses Esc
- **THEN** the review closes and leaves the parent selected and source and views unchanged

#### Scenario: Correct a duplicate name

- **WHEN** the Rust plugin rejects the submitted name because the selected impl already contains it
- **THEN** the message bar shows the reason, the name stays selected for correction, and the source pane keeps its
  contents and minimized state

#### Scenario: Cancel a draft

- **WHEN** a reader presses Escape while choosing a type or editing the draft
- **THEN** the draft disappears, the parent is selected and the source file keeps its original bytes

#### Scenario: Inspect a trait impl

- **WHEN** the selected trait impl has no permitted child types
- **THEN** Create child is unavailable and no draft appears

### Requirement: Responsive browser startup

The browser SHALL draw before waiting for its initial sync and show startup activity in the status bar. After
discovering tracked files, it SHALL prepare their verified format plugins in the background. The status bar SHALL
identify the format being prepared and the count completed out of the total. The browser SHALL accept navigation and
quit during preparation.

#### Scenario: Open a file while its format loads

- **WHEN** the reader opens a file whose format is still loading
- **THEN** the browser opens it when its format is ready if the reader still wants that file
- **AND** the browser can open a file from a ready format while other formats load

#### Scenario: Finish loading

- **WHEN** preparation finishes
- **THEN** startup progress clears and the next open uses the prepared instance
- **AND** a preparation failure is reported without preventing other formats from loading

### Requirement: Exit on terminal disconnect

The browser SHALL exit when its interactive terminal disconnects.

#### Scenario: Close an idle terminal

- **WHEN** the terminal closes while the browser waits for input
- **THEN** the Ardent process exits without another keystroke or termination request

### Requirement: Hold the creation confirmation

After successful creation and sync the browser SHALL show the created node path in the bottom message bar. It SHALL read
`browser.message_hold_ms` from the personal configuration as a nonnegative integer number of milliseconds, with a
default of 1000. A value of zero SHALL suppress the confirmation. The browser SHALL remain responsive during the hold
and clear the confirmation at expiry even without further input. Errors and active operations SHALL take precedence.

#### Scenario: Refresh while the confirmation is visible

- **WHEN** a file refresh arrives during the one-second default hold
- **THEN** the confirmation remains visible until the hold ends or another action supersedes it

#### Scenario: Configure the duration

- **WHEN** the reader sets `browser.message_hold_ms` to 2000 and creates a child
- **THEN** the idle browser displays the confirmation for two seconds

### Requirement: Invoke source property actions from the outline

The inline and modal property editors SHALL issue the same revision-checked `set-property` action as the agent when the
selected source property has a grant and plugin support. An authorized reader SHALL be able to enter a missing return
type or visibility on a Rust function. An inapplicable source property SHALL remain read-only. The description of
`rust.vis-item.visibility` SHALL identify the visibility modifier written on the declaration.

#### Scenario: Set a hidden return child

- **WHEN** a reader inspects the available actions on a function with hidden empty parts
- **THEN** the return-type action targets the function itself and lists no descendant target

#### Scenario: Set an omitted return type

- **WHEN** a reader selects `fn reset` with no written return annotation and invokes `set-property return-type u32`
- **THEN** Ardent edits the function, syncs and shows its `return-type` property as `u32`
- **AND** other empty rows retain the reader's display settings

#### Scenario: Edit from either property list

- **WHEN** a reader selects an empty writable `return-type` row in the inline list or property viewer and submits `u32`
- **THEN** the `set-property` action produces `fn reset() -> u32 {}` and both lists reflect the written value
- **AND** if the observed revision changed, the host rejects the write and the editor reports the conflict

#### Scenario: Human and agent use the same permission

- **WHEN** the current target lacks either the tag grant or plugin support for a property edit
- **THEN** the outline cannot start that edit and the project host rejects a direct request for it

#### Scenario: Understand trait visibility

- **WHEN** a reader inspects a method in a trait implementation
- **THEN** its visibility property is present and its inherited `set-property visibility` action has `enabled` set to
  false
- **AND** the type's action grants still include `set-property visibility`

### Requirement: Edit defaults on a child in the tag catalog

In a tag definition’s `children` list, `p` on a named child SHALL open its property defaults. The title SHALL identify
the parent tag with `#`, followed by the child name. The editor SHALL show the effective Boolean for `show-when-empty`,
including the default inherited from the declared child type. Saving a field SHALL persist the value on that tag and
named child. Clearing a field SHALL remove its local default. Editing a stale field SHALL preserve the newer value and
report the conflict.

#### Scenario: Show empty function parameters from the tag definition

- **WHEN** the reader opens `#rust.fn properties`, expands `children`, selects `params`, presses `p` and saves
  `show-when-empty` as true
- **THEN** the empty parameter lists appear under matching functions with no explicit override, including after
  reopening the project
- **AND** Esc returns to the selected child

#### Scenario: Inspect and restore the inherited Boolean

- **WHEN** a reader opens `#rust.fn → generic-params properties` on a project with the bundled Rust defaults
- **THEN** the editor shows `show-when-empty: false`
- **AND** setting it to true shows empty generic parameter lists under matching functions that inherit this setting
- **AND** clearing the override shows false again and hides those empty lists

### Requirement: Distinguish declaration editors by their borders

Property viewers SHALL use cyan borders for concrete nodes, light blue for tag definitions, yellow for property
declarations and magenta for actions. A child-default editor SHALL use the tag-definition color. During an edit the
color SHALL reflect the definition being edited. The action list and property viewer SHALL prefix action references and
titles with `@`. An action’s `name` property SHALL show its plain name.

#### Scenario: Navigate between editing scopes

- **WHEN** a reader opens a function’s properties, inspects its tag, then inspects a property declaration
- **THEN** the border changes at each level and going back restores the previous color

#### Scenario: Follow an action from a tag

- **WHEN** a reader inspects `@set-property` in a tag’s action list
- **THEN** the action has a magenta border and the title `@set-property properties` and shows `name: set-property`
- **AND** going back restores the tag’s light blue border

### Requirement: Edit a source node with its primary action

On an outline node, the edit binding SHALL open the current source value with the argument editor declared by the
applicable `edit-action`. The tag viewer SHALL identify that action. The action list SHALL describe its argument editor.
Nodes without an applicable action SHALL stay selected. A selected property row SHALL keep its own edit behavior.

#### Scenario: Edit a parameter declaration

- **WHEN** a reader presses `e` on `count` in `mut count: u32`, replaces the name and saves
- **THEN** the browser selects the resulting parameter and preserves its modifier and type
- **AND** editing its `declared-type` row changes only the written type

#### Scenario: Fill an empty function body

- **WHEN** a reader selects a visible `body` in the outline and presses `e`
- **THEN** a multiline editor opens with its contents, including an empty draft for `{}`
- **AND** saving replaces only the contents inside the braces

#### Scenario: Inspect a concrete child in the property viewer

- **WHEN** a reader presses the edit binding on a concrete child label inside a node's property viewer
- **THEN** the child stays selected, with its source intact
- **AND** the reader can expand the child and edit its writable properties
- **AND** setting `show-when-empty` to true on a hidden empty body reveals that body in the outline

#### Scenario: Keep layout names fixed

- **WHEN** a reader presses `e` on the function’s `params` container or a receiver without a name edit
- **THEN** the browser keeps the selection and source intact

### Requirement: Scope editable defaults to the named child

Both the expanded child in a tag definition and its dedicated property viewer SHALL list the editable defaults declared
by the child's type or its bases and any other property with a configured default for that parent and child. Configured
defaults SHALL include defaults inherited through the parent tag. Unrelated project properties SHALL be absent.

#### Scenario: An ordinary parameter list in a project with review tags

- **WHEN** a reader inspects the defaults for `#rust.fn → params` in a project that declares `review.priority`
- **THEN** the list includes `show-when-empty` and omits the unconfigured `review.priority`

#### Scenario: Clear a conditional default

- **WHEN** a reader clears a locally configured conditional default
- **THEN** the row shows the inherited value if one exists
- **AND** the row disappears if the child type does not declare the property and no inherited value exists

### Requirement: Inspect properties by contributor

The inspector SHALL show every declared property, including empty ones. Root values SHALL stay unfolded without a
separator. Other inherited properties and formulas SHALL appear once under the first direct contributor, starting with
the base and then its tags in order. Local and view rows SHALL retain their groups. Only top-level groups SHALL have
selectable separators. Configurable bindings SHALL toggle one group (Tab) or all groups with separators (Shift+Tab).

#### Scenario: Inspect an action choice

- **WHEN** the reader views an action in the expanded actions property or the action menu
- **THEN** the row shows the action name followed by its description
- **AND** each choice, including disabled choices, shows its target, arguments and declaring tags
- **AND** the arguments row lists names in order and unfolds to show their available details

#### Scenario: Fold the selected property's group

- **WHEN** a reader selects `final` in the `#system.tag` group of the `#system.action` definition and presses Tab
- **THEN** the group’s properties disappear and `>` selects its separator, which reads `#system.tag...`
- **AND** pressing Tab on the folded separator reopens the group and keeps `>` on that separator
- **AND** pressing Tab on the open separator folds the group again and keeps the separator selected

#### Scenario: Navigate between groups

- **WHEN** the reader presses `j` or Down at the last property before a top-level separator
- **THEN** the cursor selects that separator and pressing `k` or Up returns to the preceding property

#### Scenario: Fold and unfold all groups

- **WHEN** the reader presses Shift+Tab with some groups unfolded and others folded
- **THEN** only the root values and folded separators remain at that level
- **AND** if folding hides the selection, `>` moves to the separator of the group that contained it
- **AND** pressing Shift+Tab again unfolds every group with a separator
- **AND** the root values stay visible through both keypresses

#### Scenario: Inspect a reviewed Rust function

- **WHEN** a reader inspects `fn observe` with base `rust.fn` and an assigned `review` tag derived from `issue`
- **THEN** both `issue.priority` and `review.priority` appear under the function's `#review` separator
- **AND** pressing `t` on the `#review` reference opens its definition with a separator for `#issue`
- **AND** unfolding that reference in place shows the same property values and order without separators

#### Scenario: Unfold an action in place

- **WHEN** a reader unfolds `actions` and then `@set-property`
- **THEN** the action row reads `@set-property: Sets a source property on a node.`
- **AND** the expanded rows include `system.tag.final` in the same order as opening the action with `p`
- **AND** the expansion and any further inline expansions show no separators

#### Scenario: Read a long description

- **WHEN** an action, argument or property declaration has a description that exceeds the width of its list row
- **THEN** the property viewer shows a single row ending in `...`, including after selection or expansion
- **AND** in the action menu, the preview ends at a word boundary with `…` and unfolding the entry reveals the full
  description with word wrapping
- **AND** in the action menu, Enter on `@delete-node` opens deletion confirmation from either fold state

#### Scenario: Inspect the method’s available actions

- **WHEN** the reader expands the trait method’s actions
- **THEN** the allowed properties of `set-property` show `return-type` enabled and `visibility` disabled
- **AND** expanding `base: #rust.fn → actions` shows the action declarations of the tag
- **AND** each argument row shows its name and available description. Inspecting that argument shows its required flag,
  value type and applicable constraint
- **AND** expanding the method's own children reveals its fixed parameter list and body

#### Scenario: Reach the declaring owner through an earlier tag

- **GIVEN** `#urgent` inherits `#issue`, which declares `issue.priority`
- **WHEN** a node lists `#urgent` before `#issue`
- **THEN** the Inspector shows `issue.priority` once under `#urgent`
- **WHEN** the reader lists `#issue` first
- **THEN** the row moves to `#issue` and still edits the same qualified property

#### Scenario: Inspect known declarations while a plugin loads

- **GIVEN** `#urgent` inherits `#issue` and another tag references an unresolved plugin through an optional tag
- **WHEN** a reader inspects a node that lists `#urgent` followed by that other tag
- **THEN** the Inspector keeps `issue.priority` under `#urgent` even if the node also lists `#issue` last

#### Scenario: Keep command references visible while a plugin loads

- **GIVEN** `build.compile` inherits `system.command` and references a plugin that has yet to load
- **AND** `build.release` inherits both `build.compile` and `system.action`
- **WHEN** a reader inspects either reference before or after the plugin loads
- **THEN** the Inspector shows `>build.compile` and `>build.release` respectively
- **AND** an unavailable required plugin still prevents Ardent from granting the action

### Requirement: Confirm deletion from the outline

The outline SHALL let the reader invoke deletion on an eligible selected node from the action picker or with the
remappable `outline.delete` shortcut (default `d`). Before writing, it SHALL ask whether to delete that node and all its
descendants and show its node path. Only an explicit confirmation SHALL submit the reviewed target and revision. After
successful deletion and sync the outline SHALL select the surviving parent.

#### Scenario: Cancel a deletion

- **WHEN** a reader opens deletion for an impl and cancels the confirmation
- **THEN** the selected impl remains available at its original path and the file retains its original bytes

#### Scenario: Select a surviving file root

- **WHEN** the reader confirms deletion of a top-level item and sync succeeds
- **THEN** the outline selects its file root, including when the file is now empty

#### Scenario: Leave a newly empty parent

- **WHEN** deletion selects an empty parent whose visibility setting hides empty nodes and the reader navigates away
- **THEN** the outline immediately hides the parent and skips it during subsequent navigation

#### Scenario: Source changes while confirmation is open

- **WHEN** the selected file changes externally before the reader confirms
- **THEN** Ardent reports a stale request and preserves the external edit

#### Scenario: Delete again after minimizing a completed action

- **WHEN** a reader minimizes a completed action log, selects an eligible node and presses `d`
- **THEN** the outline opens a fresh confirmation for that node

### Requirement: Follow an action or an allowed reference in the property viewer

The inspect command (default `p`) SHALL open the selected action, argument or property declaration. On a tag application
or child-type choice it SHALL show the reference's own fields. The tag command (default `t`) and unfolding SHALL show
the referenced tag definition. Closing a viewer SHALL restore the invoking row and folds. Inspection SHALL leave source
unchanged.

#### Scenario: Follow visibility through a function's action

- **WHEN** a reader presses `p` on `set-property`, opens the `property` argument's `allowed-values`, selects
  `visibility` and presses `p`
- **THEN** the viewer shows the declaration of `rust.vis-item.visibility`
- **AND** closing it selects `visibility` in the open list, and closing the action viewer selects `set-property`

#### Scenario: Inspect a permitted child type and its grant

- **WHEN** a reader selects `rust.fn` in the `child-type` argument's allowed values on a Rust impl
- **THEN** pressing `p` opens the choice's properties, including `enabled` and `granted-by`
- **AND** closing that viewer and pressing `t` opens the `#rust.fn` definition
- **AND** unfolding the original choice shows the same definition in place

#### Scenario: Check whether a tag application is required

- **WHEN** a reader selects an application of `review` marked `required: false` in a tag definition
- **THEN** pressing `p` shows `required: false` on the reference
- **AND** pressing `t` on that reference or unfolding it shows the `#review` definition

### Requirement: Choose a constrained value

When editing a writable property or supplying a creation field, the browser SHALL offer a keyboard dropdown for Boolean
values, Tag references and nonempty fixed choices. The current value SHALL be selected if it is offered. Unrestricted
text fields SHALL keep the text editor. These dropdowns SHALL use the same borderless menu as the child-type field.

#### Scenario: Select a Boolean or Tag value

- **WHEN** the reader edits a Boolean property without a restriction
- **THEN** the dropdown offers `false` and `true`
- **AND** a Tag property without a restriction offers the known tag IDs
- **AND** a nonempty fixed list restricts choices in declaration order. An empty fixed list uses the ordinary editor or
  eligible Tag choices
- **AND** inspecting `system.root.tags` shows `List<Tag>` and `allowed-values: []`. The picker offers current tags,
  including newly declared ones
- **AND** an empty String in the choices remains selectable on a required property. Saving it reports the unmet
  requirement
- **AND** an unset constrained String has a blank value inline and in the viewer. Editing it shows its choices. Saving a
  permitted empty String displays `(empty)` after saving and reopening
- **AND** Enter accepts the highlighted option and Esc cancels the draft without writing

### Requirement: Inspect the inputs of a chosen child type

The inspector SHALL show typed references in the selector’s allowed values. After the reader supplies the action
arguments, the picker SHALL preview the action. The creation form SHALL show each outstanding property and its owner in
preview order, and keep descriptions, allowed values and constraints accessible. Completing or cancelling the form SHALL
follow the ordinary preview and confirmation flow.

#### Scenario: Read a creation field’s help while typing

- **WHEN** the current field’s help exceeds the height of the bottom bar
- **THEN** the reader can use Page Down and Page Up to read it while editing the value

#### Scenario: Inspect a selector and choose a Rust function

- **WHEN** a reader inspects `@create-node → arguments → child-type` on an inline module
- **THEN** its base is `#system.argument`, its value type is Tag, and its allowed values include a reference to
  `#rust.fn`
- **WHEN** the reader chooses `rust.fn` in the action picker
- **THEN** the form requests the new function's `system.root.name` and displays its context-specific description, “The
  name of the function”

#### Scenario: Create and edit a field in the outline

- **WHEN** the reader chooses field creation on a braced struct
- **THEN** the inline form focuses `name` and shows `declared-type` next. Submitting with an empty required input
  focuses that input and preserves the draft and source
- **WHEN** the reader supplies both values and confirms the completed preview
- **THEN** the outline selects the new field, where the reader can set its declared type at the refreshed revision
- **AND** on a tuple struct the same choice opens with only the type input

#### Scenario: Type while the next creation form is loading

- **WHEN** the reader chooses a type and starts typing its name while preview is resolving the inputs
- **THEN** the new field receives that text, and a completed preview waits for a fresh confirmation

#### Scenario: Enter Markdown code with two lines

- **WHEN** the reader presses Alt+Enter while typing code in a creation field
- **THEN** the form inserts a line break and preserves both lines through preview and confirmation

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
width, the preview SHALL retain the visible prefix and end with `...` in the viewer or `…` in the action picker.
Unfolding the row SHALL make the complete path available.

#### Scenario: Select a move with a long path

- **WHEN** the reader selects a long node path in the property viewer or a placement in the move action picker
- **THEN** selection keeps the path on one row, unfolding allows the reader to page across it in the property viewer or
  read it in full in the picker, and folding restores the preview
- **AND** choosing a placement uses its full node path

### Requirement: Add a declaration from the property viewer

The property viewer SHALL provide `@add-property` for the node or tag inspected at its current level. The action SHALL
take no arguments. Its default key SHALL be `o`. The draft SHALL require `system.root.name` and `system.property.type`
on the new property. The type picker SHALL include enabled provider types. The draft SHALL offer allowed values where
supported. The viewer SHALL place the draft and the saved row last in the owner's group, including when this is its
first declaration.

#### Scenario: Declare a property while an inherited row is selected

- **WHEN** a reader viewing the concrete function `parse` selects an inherited row and presses `o`
- **THEN** the draft appears in the group for `parse` and asks for the property's name and value type
- **AND** saving `review-note` as a string leaves its empty row at the bottom of that group
- **AND** a sibling function with the same base and tags has no such row

#### Scenario: Declare on a tag from a nested viewer

- **WHEN** the reader follows `#review` into its own property viewer and adds a property there
- **THEN** the saved property appears last in the group's list of declarations owned by `review`
- **AND** after reopening, nodes carrying `review` show the declaration in the appropriate contributor group

#### Scenario: Reject or cancel a draft

- **WHEN** a reader attempts to add a property to a final entity or submits a duplicate name on the same owner
- **THEN** the viewer identifies the owner and reason and preserves the project files
- **WHEN** a reader cancels an open draft before saving
- **THEN** the viewer returns to the same entity and creates neither a declaration nor a view entry

#### Scenario: Press the same key in the outline

- **WHEN** the reader presses `o` with the outline focused on a node that supports child creation
- **THEN** the outline opens its existing child creation draft

### Requirement: Edit a project property declaration

The property viewer SHALL let readers edit the name, description, inline visibility, empty visibility, fixed choices and
formula of properties declared in project configuration or directly on a node. Reference properties SHALL also offer a
target-tag setting. Editing an inherited declaration SHALL update its owner. A final owner SHALL still permit changes to
these settings. The property editor SHALL omit the former required flag.

#### Scenario: Rename a property

- **WHEN** a reader edits the name of a project or node-local declaration and saves a valid unused name
- **THEN** the viewer follows the renamed declaration and existing values and ownership markers keep their meaning after
  reopening
- **AND** a name collision preserves both declarations and their values

#### Scenario: A rename leaves a failing rule

- **WHEN** a valid new name causes an invariant to fail
- **THEN** the viewer follows the renamed declaration and shows the failure on its receiver

#### Scenario: Change inheritance from a function

- **GIVEN** `review.priority` is optional, has the prototype value 3 and two functions carry `review`
- **WHEN** a reader inspects that declaration from either function and clears its `formula` row
- **THEN** functions without a local value show an empty priority and a function's own priority remains visible
- **AND** the review tag retains its value of 3 and restoring the formula reconnects the inheritors

#### Scenario: Change restrictions on a node-local Reference

- **WHEN** a reader edits the target tag on a node's own Reference property
- **THEN** saving updates that declaration and subsequent pickers use the new restrictions
- **AND** a restriction that excludes a saved value produces an error and preserves the previous declaration
- **AND** a scan failure in a saved target’s source preserves the declaration and identifies the file to fix
- **AND** clearing the restriction restores unrestricted choices for that setting

#### Scenario: Open a document with a Reference property

- **WHEN** the reader opens a document or inspects a Reference property
- **THEN** the browser defers loading eligible targets until the reader opens the picker
- **AND** further reference edits in the same document snapshot reuse the target catalog

#### Scenario: Inspect fixed choices

- **WHEN** a reader presses `a` on `allowed-values` for a project or node-local declaration, enters a typed choice and
  saves
- **THEN** the picker immediately offers the new choice in order and still offers it after reopening

### Requirement: Reveal reference addresses on focus

The browser SHALL render references inside unfocused property values and picker choices as pink target names. Focusing a
value or choice SHALL reveal its full stored reference, including its deletion ID when present.

#### Scenario: Distinguish references with the same name

- **GIVEN** two rows contain references whose node paths end in `item.1`
- **WHEN** the cursor moves from the first row to the second
- **THEN** the first shows the pink name `item.1` and the second shows its full `@[...]` address

#### Scenario: An orphan and a live node share a name

- **GIVEN** one property refers to a live node named `item.1` and another holds an orphaned reference with that name
- **WHEN** the cursor is on a different row
- **THEN** the live reference shows `item.1` and the orphan shows `×item.1` in pink
- **AND** focusing the orphan reveals its stored address, including any deletion ID

### Requirement: Display list property values in square brackets

The viewer and inline rows SHALL show list items in order inside square brackets. An empty list SHALL show `[]`. Long
summaries SHALL follow the single-line truncation rule.

#### Scenario: View assigned tags and their allowed values

- **GIVEN** a node has the tags `urgent` and `review`
- **WHEN** the reader views its properties
- **THEN** the assigned tags appear as `[#urgent, #review]`
- **AND** an unrestricted declaration shows `[]` for its allowed values

### Requirement: Edit a writable list in the property viewer

The viewer SHALL unfold writable lists and fixed choices into typed rows. On an editable item, `e` SHALL edit that
occurrence and `d` (delete-property) SHALL remove it. Both SHALL preserve the order and values of other items. On a list
header or anywhere inside a list, `@append-list-item` SHALL append to the nearest enclosing list if it is writable. The
viewer and inline rows SHALL bind `a` to `@append-list-item` and `o` to `@add-property` by default.

#### Scenario: Declare a property while a list item is selected

- **WHEN** the reader presses `o` on a list item in the viewer of a node or tag that accepts declarations
- **THEN** the declaration form opens for that node or tag
- **AND** the list keeps its items
- **WHEN** the reader rebinds append in property navigation
- **THEN** the declaration shortcut keeps its binding

#### Scenario: Declare a list on a node or tag

- **WHEN** the reader selects `List` in the value type picker
- **THEN** the next picker offers String, Boolean, Integer, Number, Tag and Reference as item types
- **AND** selecting an item type continues to the restriction prompt and determines the type of the saved list

#### Scenario: Create a restricted list

- **WHEN** the reader creates a List of String with fixed choices `asdf` and `zcxv`
- **THEN** the declaration offers both choices and its owner starts with both items in the entered order
- **WHEN** the reader removes the second item and reopens the viewer
- **THEN** unfolding the property shows only `asdf` and the picker still offers both choices

#### Scenario: Inspect a saved list with fixed choices

- **GIVEN** item.2 has an empty List of String with two allowed choices
- **WHEN** the reader opens the property viewer
- **THEN** the list has no item rows and the declaration's `allowed-values` lists both choices
- **WHEN** the reader appends `zcxv` and reopens the viewer
- **THEN** unfolding the property shows the single saved item `zcxv`

#### Scenario: Repair a required Reference list

- **GIVEN** two items in a required Reference list point to targets that lost their required tag
- **WHEN** the reader corrects one item
- **THEN** the editor prompts for the other unavailable item
- **AND** confirming a valid list saves all corrections together, while cancelling preserves the original list

#### Scenario: Show a literal String item

- **WHEN** a reader moves the cursor away from a String list containing `@[notes.md#item.2]`
- **THEN** its header, item row and fixed-choice picker show the literal String

#### Scenario: Select a list header

- **WHEN** the reader presses `e` on a list header
- **THEN** the header stays selected and no editor opens
- **WHEN** the reader presses a list command on a derived list
- **THEN** the underlying data stays unchanged

#### Scenario: Edit a list on a final owner

- **GIVEN** a final project tag declares the choices `todo`, `in review` and `done`
- **WHEN** the reader unfolds the choices, edits the middle item and presses Esc
- **THEN** reopening shows the original three choices in order
- **WHEN** the reader enters an invalid typed item
- **THEN** the editor identifies the item and preserves the saved list and its uses

#### Scenario: Start or empty a list

- **WHEN** the reader adds the first item to an empty writable list and saves
- **THEN** the item appears after reopening
- **WHEN** the reader removes that last item and saves
- **THEN** the local list is empty and can accept another first item

### Requirement: Delete a project property from its declaring owner

In the property viewer and inline, `@delete-property` SHALL offer to delete a project-authored declaration when the
reader presses `d` on the declaring owner's property row. A compact, centered confirmation dialog SHALL identify the
property and explain that its saved values will be removed. An inheriting entity SHALL have no action to delete the
declaration, including when it owns a copy of the value.

#### Scenario: Confirm deletion of a shared declaration

- **GIVEN** separate tags declare `review.state` and `audit.state`
- **WHEN** the reader presses `d` on `state` in the viewer for the `review` tag and confirms
- **THEN** Ardent removes `review.state`, its stored values and its named child defaults, including hidden uses
- **AND** `audit.state` and its values survive reopening

#### Scenario: Cancel deletion of a node-local property

- **WHEN** the reader presses `d` on a node-local list header and cancels
- **THEN** the declaration and every saved list item remain available

### Requirement: Edit a property's explicit default

The Inspector SHALL let readers set, change and remove the explicit default of a writable project or node-local
property. It SHALL distinguish an omitted default from an explicit value, apply the property's type and restrictions and
keep the intrinsic default read-only. Editing a default SHALL leave existing values intact.

#### Scenario: Change one property's default

- **WHEN** a reader sets the default of `issue.priority` to 5 from its declaration and reopens it
- **THEN** the Inspector shows the explicit 5 and another Integer declaration remains unchanged
- **WHEN** the reader removes that default
- **THEN** the next default request uses the type's zero and no instance value changes

#### Scenario: Recognize an explicit false

- **WHEN** a reader sets an optional Boolean property's default to `false`
- **THEN** the Inspector shows a saved `false` on the declaration and a missing instance value stays blank

### Requirement: Unset a selected property value

The browser SHALL expose `@unset-value`, bound by default to `x` on a property row in the property viewer and inline. It
SHALL clear a writable local contribution through its owning writer without applying a default. The action SHALL be
unavailable for read-only properties and where the writer cannot represent absence. The declaration SHALL remain
available for another edit.

#### Scenario: Use a type default

- **GIVEN** an optional Integer has no explicit default and its intrinsic default is zero
- **WHEN** a reader presses `x` on a saved priority of 3
- **THEN** the priority becomes unset and the writer stores no zero
- **WHEN** the reader explicitly saves zero
- **THEN** the priority shows zero after reopening

#### Scenario: Clear a constrained priority

- **GIVEN** an optional priority permits 1 through 10, defaults to 5 and holds 3
- **WHEN** the reader presses `x` in the viewer or inline and reopens the project
- **THEN** the priority is unset and the declaration still has its range and default

#### Scenario: Unset a scalar or list

- **WHEN** a reader unsets an inherited optional integer inline, reopens the viewer and inspects the property
- **THEN** the node has no value and its prototype retains its original value
- **WHEN** a reader clears an optional replacement list that contains items
- **THEN** the list is unset and an explicitly saved empty list still displays as `[]`
- **WHEN** the reader unsets the optional fixed choices on a required String property
- **THEN** the property still requires a String and accepts a previously unlisted String
- **WHEN** the reader clears the required String itself
- **THEN** the property stays unset on reopen and Ardent reports the missing value
- **AND** a read-only computed row still offers no clear action

#### Scenario: Restore visibility

- **WHEN** a reader presses `x` on an optional `show-when-empty` setting with value false
- **THEN** the writer clears the setting without saving an explicit true
- **AND** the browser still follows the visibility rules for a missing setting

#### Scenario: Clear a stored deadline

- **WHEN** the reader presses `x` on a writable Markdown deadline
- **THEN** the supplying view entry loses its deadline field and keeps its identity and unrelated data
- **AND** the Markdown source stays intact and entering an empty date in the ordinary editor still fails

#### Scenario: Reject a stale clear

- **WHEN** another session changes the selected value or removes write permission before the clear
- **THEN** Ardent rejects the edit and preserves the current data

#### Scenario: Clear a tag color and retain required settings

- **WHEN** a reader unsets the color of a project tag and reopens the viewer
- **THEN** its labels use the existing uncolored style and its color row accepts another edit
- **WHEN** the selected setting is an argument’s `required`, a property’s `inline` or an action’s `enabled`
- **THEN** its Boolean value is required and the unset action is unavailable

### Requirement: Preview the effects of a property edit

An edit that would exclude a saved choice SHALL show its number of uses and offer replacement with a remaining eligible
choice or cancellation. Inline and viewer edits SHALL use the same confirmation rules for choice replacement. Changing,
clearing or restoring a formula SHALL take effect without an inheritance preview or confirmation. Other receivers SHALL
keep their local contributions.

#### Scenario: Replace an option in use

- **GIVEN** two saved uses of `review.state` are `done` and the other choices are `todo` and `closed`
- **WHEN** the reader removes `done` from the draft
- **THEN** the prompt counts two uses and offers the remaining choices or cancellation
- **WHEN** the reader chooses `closed` and saves
- **THEN** reopening shows both uses as `closed` and the picker offers `todo` and `closed`
- **WHEN** removing a choice leaves every saved use valid, including removal of the last fixed choice
- **THEN** the reader can save without a replacement prompt

#### Scenario: Unlink only entities that inherit

- **GIVEN** two entities inherit a property and a third already owns a value
- **WHEN** a reader clears the formula
- **THEN** the first two stop displaying the inherited value and the third keeps its own
- **AND** no confirmation appears and no entity acquires a new local override
- **WHEN** the reader restores the formula
- **THEN** the first two resume inheritance and the third still owns its value

#### Scenario: Switch between union and replacement

- **GIVEN** a receiver stores `[c]` and inherits `[a, b]` under `union(this)`
- **WHEN** a reader saves `replace(this)`
- **THEN** the receiver shows `[c]` immediately without a confirmation prompt
- **WHEN** the reader switches back to `union(this)`
- **THEN** the receiver shows `[a, b, c]` and still stores only `[c]`

### Requirement: Inspect and edit a value type's settings

The property viewer SHALL unfold a declaration's `type` when the type exposes settings. The reader SHALL be able to edit
or clear an optional setting on a writable declaration and inspect the same settings on a read-only one.

#### Scenario: Edit Integer settings from the property viewer

- **WHEN** the reader inspects an Integer or List of Integer declaration and unfolds `type`
- **THEN** the viewer shows `min` and `max`, including when both are empty
- **WHEN** the reader sets both bounds, clears one with `x` and reopens the viewer
- **THEN** the remaining bound still applies

### Requirement: Browse tags in the outline

By default, `T` SHALL open the project's tag catalog in the outline pane. The outline SHALL show all available tags,
including unused tags, under foldable groups named for each namespace exactly as declared, with `project` for
unqualified project tags. Packages sharing a namespace SHALL share its group. Normal outline navigation and property
inspection SHALL work on the corresponding rows. The reader SHALL be able to return to the source outline.

#### Scenario: Browse two packages with the same namespace

- **WHEN** a reader opens Tags in a project with the Markdown format plugin, the markdown-task view plugin and an unused
  project tag
- **THEN** expanding `markdown` shows both `#markdown.checkbox` and `#markdown.task`, and expanding `project` shows the
  unused tag
- **AND** folding one group hides its rows while the other expanded groups remain visible

#### Scenario: Distinguish project properties and actions by type

- **WHEN** a reader unfolds `project`
- **THEN** a project tag whose base derives directly or indirectly from `#system.property` appears with `⁘`, one whose
  base derives from `#system.action` appears with `@`, and other project tags appear with `#`
- **AND** inspection, rename and delete resolve the selected tag by its full ID

#### Scenario: Sort entries inside a source group

- **WHEN** a reader unfolds a namespace group containing actions, properties and ordinary tags
- **THEN** the rows appear directly under the group, ordered by kind (actions, properties, tags) and then by full ID
  within each kind

#### Scenario: Unfold direct property declarations

- **WHEN** a reader unfolds a tag, property or action in the catalog
- **THEN** its children are exactly the properties declared on that entry, including additions from a project extension
- **AND** each child is a leaf whose property viewer opens the corresponding qualified declaration
- **AND** an entry with no direct declarations has no children, even if its prototypes supply properties

#### Scenario: Manage a definition using outline commands

- **WHEN** the reader presses `o` anywhere in the tag outline
- **THEN** `project` unfolds and the new tag draft appears after its last tag, in view
- **WHEN** the reader completes the required fields and confirms
- **THEN** the new tag appears under `project` even if no node carries it
- **WHEN** the reader presses `p` on `#review`
- **THEN** the property viewer title identifies `#review` with a single leading hash
- **WHEN** the reader opens its properties with `p` and adds a property using the existing declaration editor
- **THEN** nodes carrying the tag show that property
- **AND** the reader can edit the project tag's name and invoke deletion with `d`. Built-in and plugin declarations keep
  their supplied identities.

#### Scenario: Rename a project tag with the Vim editor

- **WHEN** the reader presses `e` on a project tag with the Vim editor enabled
- **THEN** the edit shows a vertical cursor at the insertion position

### Requirement: Assign or create a tag inline

With a node selected in the source outline, `t` SHALL open a tag name field on that node. The field SHALL accept a
qualified name with or without a leading `#`. Enter on an existing choice SHALL append the tag and refresh the outline.
Missing property values SHALL appear in the error outline. A valid unused name SHALL offer creation even when longer
names match.

#### Scenario: Assign an existing tag

- **WHEN** the reader presses `t`, types `#review` and accepts the existing `#review` on a node carrying `#urgent`
- **THEN** the outline immediately shows both tags in assignment order, the node retains its base, and reopening
  restores both tags
- **AND** pressing `t` on a tag reference in the property viewer still opens its definition

#### Scenario: Create a shorter name inline

- **GIVEN** `#reviewer` exists and `#review` does not
- **WHEN** the reader types `review`
- **THEN** the first, selected choice is `Create #review`, followed by `#reviewer`
- **WHEN** the reader chooses creation
- **THEN** the required base field initially selects `#system.tag`. Enter accepts it, or the reader can select any
  existing tag
- **AND** the reader can finish the draft without supplying any domain properties
- **WHEN** the reader completes the draft
- **THEN** the new tag and its assignment appear immediately and survive reopening
- **AND** cancelling before submission leaves both the catalog and the node as they were

### Requirement: Search dropdown choices by partial names

Dropdowns SHALL fuzzy-match every search term against eligible names, ignoring case. Matches SHALL rank by score, with
ties in declaration order. Tag choices SHALL show full names and accept an optional `#`. Plain j/k SHALL enter text.
Ctrl+j or Down SHALL select the next match, Ctrl+k or Up the previous. Enter SHALL accept and Esc SHALL cancel. The
personal setting SHALL default to seven visible suggestions. Scrolling SHALL reach every match.

#### Scenario: Filter across the full list

- **GIVEN** a property editor has more than seven eligible tags and `#markdown.checkbox` is outside the initial visible
  rows
- **WHEN** the reader types `m` and continues to `markdown.ch`
- **THEN** the menu narrows with each letter and shows `#markdown.checkbox` by its full name
- **AND** changing the visible limit to three shows up to three suggestions at once and permits scrolling to later
  matches

#### Scenario: Find a qualified name from two fragments

- **WHEN** the reader types `sys ro` in a tag dropdown
- **THEN** the suggestions include `#system.root` and Enter on that choice selects the full tag ID

#### Scenario: Use the same keys in other drafts

- **WHEN** a fixed-choice field, a property editor or a child creation dropdown has focus
- **THEN** typing `j` or `k` filters its choices, Ctrl+j/Ctrl+k and the arrow keys move the highlight, and Enter submits
  only an eligible choice
- **AND** cancelling a search with no match preserves the prior value

### Requirement: Copy a property onto an entity

Add Property SHALL open an empty name field, in Insert mode with a visible caret when Vim editing is enabled.
Suggestions SHALL include built-in, enabled format and view plugin, project, computed and node-local declarations. The
reader SHALL be able to search by local or qualified name, create a property, or copy a declaration once onto the
current owner. Later edits SHALL affect only the edited declaration and its own uses.

#### Scenario: Start with an empty search

- **WHEN** a reader opens Add Property with Vim editing enabled and presses Enter before typing or selecting a row
- **THEN** the empty field stays open in Insert mode and the owner gains no declaration
- **WHEN** the reader types a prefix and navigates to another suggestion
- **THEN** the typed text remains available for further editing

#### Scenario: Copy a built-in property or a declaration from another source

- **WHEN** a reader searches for `color` and chooses `⁘system.tag.color`
- **THEN** the owner gains an independent Color property named `color`
- **AND** the reader can also choose a declaration belonging to an enabled plugin unused by the current source, or one
  belonging to a node in another source

#### Scenario: Remove a copy immediately

- **WHEN** a reader copies `#qa-field` and deletes the new declaration from the owner's list or its property details
- **THEN** cancelling preserves the copy and confirming removes it, while `#qa-field` remains available to other owners

#### Scenario: Create or copy from a prefix

- **GIVEN** a project property `#severity` with integer values and inline display
- **WHEN** the reader types `sev` in the add-property name field
- **THEN** the first choice creates a new local declaration named `sev`, and the reader can move down to `#severity`
- **WHEN** the reader selects `#severity` and reopens the viewer
- **THEN** the entity owns an inline integer property named `severity`

### Requirement: Confirm destructive edits in a modal

A destructive edit requiring confirmation SHALL show a modal identifying the proposed change and its known effects.
While the modal is open, input SHALL go to the confirmation. The reader SHALL be able to cancel before any write.

#### Scenario: Cancel deletion of a project tag

- **WHEN** the reader presses `d` on a project tag used in two places
- **THEN** the modal names the tag and reports two uses
- **WHEN** the reader cancels
- **THEN** both uses and the tag definition remain available

### Requirement: Append a prototype in a tag's property viewer

The reader SHALL be able to append an existing tag from a definition's `tags` list, including when that list is empty.
Ardent SHALL save the prototype in project configuration and reject duplicate and cyclic references.

#### Scenario: Extend a project tag from its property list

- **WHEN** the reader presses `a` on the empty `tags` row of `#issue`, selects `#reviewer` and presses Enter
- **THEN** reopening `#issue` shows `#reviewer` in its list of contributing tags

### Requirement: View multiline text without editing

The browser SHALL provide a configurable view-text command, bound by default to `v`, for multiline property values and
proposed plan arguments. The read-only viewer SHALL use the multiline editor window layout and support scrolling by
wrapped line and by page. In the property viewer, a single-line `system.node.content` SHALL show its value on the row.
Multiline content SHALL show `content: (N lines)` and open its full value with the view-text command, including when the
property is writable.

#### Scenario: Inspect a read-only property

- **WHEN** the reader selects a read-only multiline property and presses `v`
- **THEN** the viewer opens at the beginning of its text
- **AND** the viewer removes the indentation shared by nonblank lines and preserves nested indentation and blank lines
- **AND** typing and edit commands leave the value unchanged
- **AND** Esc returns to the same property after scrolling

#### Scenario: Read single-line content

- **WHEN** the reader selects a populated single-line `content` row and presses the view-text key
- **THEN** the read-only View content window opens with the full value
- **AND** Esc returns to the selected row

#### Scenario: Read the original source

- **WHEN** the reader selects a node’s `source-range` and presses the view-text key
- **THEN** the read-only viewer opens the exact source slice, preserving markers, indentation and line breaks
- **AND** the command works for single-line and empty ranges

### Requirement: Compose a question from the outline

In a project outline, the default key `:` SHALL focus the bottom message bar on a node or a concrete property, inline or
in the property modal. The insertion cursor SHALL stay visible. When the agent is ready, Enter SHALL send a nonblank
question once with the selection at submission and open Ask agent. Esc SHALL discard the draft and restore the original
focus. Diagnostics and progress SHALL preserve the draft and cursor.

#### Scenario: Submit text from the bar

- **WHEN** the reader selects `notes.md#list.1`, presses `:`, types `Explain q: why?` and presses Enter
- **THEN** the modal opens with the label `Ask agent: notes.md#list.1` and shows `You` beside `Explain q: why?`
- **AND** the opening shortcut contributes no character to the submitted text

#### Scenario: Cancel or leave the draft blank

- **WHEN** a warning arrives while the reader edits the draft
- **THEN** the warning remains readable and the reader can continue editing at the same cursor position
- **WHEN** the reader presses Esc, or submits only whitespace
- **THEN** the agent receives no request and the transcript gains no turn
- **AND** Esc restores focus to the same node or property

#### Scenario: Another request is pending

- **WHEN** the reader tries to submit a new bar question while an earlier request awaits a result or a decision
- **THEN** the draft keeps focus and its cursor position, and the bar names the pending target and offers Tab to reopen
  it
- **AND** the submission neither replaces the pending request nor approves an edit
- **AND** Tab opens the pending request and preserves the draft until the reader returns to the bar

#### Scenario: Ask about a property in the modal

- **WHEN** the reader presses `:` on `⁘issue.due` in the property modal, types “Why is this overdue?” and presses Enter
- **THEN** Ask agent opens with the owning node path and `⁘issue.due` in its label
- **AND** Esc returns to the same row in the property modal

#### Scenario: Keep personal shortcuts

- **WHEN** the reader remaps `outline.compose_agent` and assigns `:` to another property action
- **THEN** the remapped outline key opens the message bar and the personal property key remains active
- **AND** the reader can bind `properties.compose_agent` separately for inline and modal properties

### Requirement: Read and continue a conversation in Ask agent

The default outline key `G` SHALL open or resume Ask agent. The default keymap and hints SHALL show `G` and leave `g`
free. The modal SHALL own its input and show `Ask agent: <node path>` with the qualified property appended when
selected. The transcript SHALL wrap, scroll and label turns `You` and `Agent`. Esc SHALL return to the originating
selection or the suspended message bar draft.

#### Scenario: Start directly and type a follow-up

- **WHEN** the reader presses `G` on a selected node before starting a conversation
- **THEN** Ask agent opens for that node with its own input ready for the first question
- **WHEN** the reader types `Explain A:B` into that input and presses Enter
- **THEN** the modal submits that text and keeps focus inside the modal
- **AND** the colon in the modal opens no message-bar editor

#### Scenario: Read a reply longer than the window

- **WHEN** an agent reply wraps across several pages
- **THEN** the reader can scroll from the question to the last line of the reply and back
- **WHEN** the reader closes the modal, browses to another node and presses `G`
- **THEN** the modal restores its reading position, exchange and target label

#### Scenario: A reply arrives while browsing

- **WHEN** the reader closes the modal with Esc while awaiting a reply and the reply arrives
- **THEN** focus stays in the outline and the message bar indicates a reply is ready with the configured reopen key
- **AND** reopening the modal shows the reply once
- **WHEN** the modal has no outline shortcut and the message bar has one
- **THEN** the notice gives the configured bar shortcut followed by Tab

#### Scenario: An existing shortcut uses an agent default

- **WHEN** a personal outline binding already uses `:` or `G` and the corresponding agent binding uses its default
- **THEN** the personal binding and the other browser preferences stay active

#### Scenario: Send a literal command example

- **WHEN** the reader types `>create rust.fn --name reset` in the Ask agent input and submits it
- **THEN** the agent receives the literal text and the browser invokes no command

### Requirement: Open one explicit file

In an interactive terminal, `ardent browse <file>` SHALL open the named file at its file node, using a single-file
outline and source preview. It SHALL bypass project discovery, tracking and sync. The command SHALL report a file or
scan error for the requested path if it cannot open the document.

#### Scenario: Open a file outside a project

- **WHEN** a reader runs `ardent browse notes.rs` beside a Rust file outside any Ardent project
- **THEN** the browser opens its outline directly and selecting a function previews that function's source
- **AND** closing the browser leaves no `.ardent/` directory

#### Scenario: Explicitly open an ignored file

- **WHEN** a reader opens an ignored file by absolute path inside a project that also tracks other files
- **THEN** the browser opens only the requested file without listing siblings or running project sync
- **AND** inspecting its nodes offers no project tag assignment and creates no structure or stored view entry

#### Scenario: Omit the file argument

- **WHEN** a reader runs either `ardent` or `ardent browse` from a project directory
- **THEN** the browser opens the project explorer with its tracked files

### Requirement: Select a format for an explicit file

The CLI SHALL use the matching user-installed format plugin even inside a project. It SHALL match manifest file patterns
with the file's parent as the root. When no format matches or several formats match, it SHALL report the path and the
selection problem. For an ambiguous match it SHALL name the matching formats.

#### Scenario: A project pins another copy

- **WHEN** the user-installed Rust format matches a file and its enclosing project pins a different Rust package
- **THEN** explicit browsing uses the user copy's outline and properties

#### Scenario: The format cannot be selected

- **WHEN** no user-installed format matches the file
- **THEN** the command reports the missing match and leaves the file intact
- **WHEN** two user-installed formats match
- **THEN** the command identifies both formats and leaves the file intact

### Requirement: Inspect one source file from another view

An existing browser view SHALL be able to open the single-file document in the running browser, supplying its path and a
known format plugin. Both entry points SHALL derive node paths, preview ranges, properties and edit targets from the
same source bytes.

#### Scenario: Open a document from a browser view

- **WHEN** a view opens a file with a known format, regardless of project tracking rules, and the reader selects a
  source node
- **THEN** its preview shows the selected passage in the actual file and `p` shows the format properties for that node
- **AND** the same source edits are available as when opening that file directly with that format

### Requirement: Select the effective presentation label

The browser SHALL use the resolved nonempty `system.node.label`. An empty presentation SHALL show the ordinary outline
label. Templates SHALL continue to expand the reserved `$label` as the ordinary label. A failed child summary on a list
item SHALL fall back to its item label and identify the failed property in the inspector.

#### Scenario: Clear the presentation

- **WHEN** the effective presentation is empty
- **THEN** the row shows the ordinary outline label and selecting it opens the same source

#### Scenario: Inspect an unrestricted argument

- **WHEN** a reader inspects an action argument whose base allows any value
- **THEN** its declared `allowed-values` row appears empty

#### Scenario: Inspect a property with a stored value

- **WHEN** a reader inspects a property that has neither a formula nor a template
- **THEN** all declared rows appear, including an empty `formula` and unset constraint rows

#### Scenario: Inspect a reference target restriction

- **WHEN** a reader unfolds `type` on a Reference or List of Reference property
- **THEN** the type shows its optional `target-tag` setting and an editable declaration permits changing or clearing it
- **WHEN** the reader inspects a String property such as `label`
- **THEN** its declaration has no `target-tag` field

#### Scenario: Inspect how a property gets its value

- **WHEN** the reader moves the property cursor onto `label` in a Markdown checklist's properties
- **THEN** the row shows the literal template `$label [${checked-count}/${item-count}]`
- **AND** the same cursor behavior applies to other interpolated string properties in the property viewer and inline
  outline
- **AND** the property declaration has no separate `template` field
- **WHEN** the cursor moves to another property
- **THEN** the label row shows its resolved value, such as `list [2/3]`
- **WHEN** the reader inspects `item-count` or `checked-count` under `#utils.check-counter` in the tag catalog
- **THEN** the inspector shows the CEL formula for the selected property
- **AND** inspecting a node whose tag or instance supplies a different expression shows the effective source for that
  node

### Requirement: Identify settings by provider

Settings SHALL list `system` and configured plugin packages as the top-level rows. Each scope SHALL show its authored
YAML in source order within each provider, even in projects that do not track YAML. Selecting a source node SHALL
preview its original bytes and expose its properties and effective edit-action.

#### Scenario: Configure packages that share a namespace

- **WHEN** the reader opens the provider list with the `markdown` and `markdown-task` packages enabled
- **THEN** the list includes separate entries for `system`, `markdown` and `markdown-task`
- **AND** selecting either plugin identifies that package's settings

#### Scenario: Browse nested settings

- **WHEN** a reader opens settings with `formats.markdown.files` set to a list of patterns
- **THEN** the reader can unfold `markdown`, unfold `files` and select each pattern to preview its value
- **AND** folding all returns selection to `system` at the top level
- **AND** a package configured as an empty mapping has no child settings

#### Scenario: Cycle between settings scopes

- **WHEN** a reader presses `S` three times from the explorer or a source outline
- **THEN** the browser opens Project Settings, opens User Settings, then restores the original selection
- **AND** each scope lists only settings authored in that file
- **AND** both scopes keep the project explorer available with its usual layout, navigation and file updates
- **AND** opening a tracked file from the explorer leaves settings and opens its project outline
- **AND** Esc from either settings outline restores the original selection directly

#### Scenario: Edit settings through their YAML nodes

- **WHEN** a reader inspects a scalar with `p` and saves a permitted source edit
- **THEN** the single-file session validates the complete candidate configuration for the selected scope
- **AND** a valid edit updates that source file and refreshes the selected node without storing annotations
- **AND** a rejected edit preserves the original bytes and reports the validation error

#### Scenario: Open settings without a user configuration

- **WHEN** the optional user settings file is missing
- **THEN** User Settings shows the expected path and the reader can return without creating a file

### Requirement: Inspect and edit composite value fields

The property viewer SHALL show the type’s compact representation on the parent. The edit key on that row SHALL leave the
view and selection unchanged. Unfolding the value SHALL show its fields. A writable field SHALL edit the composite
through its property writer. A computed composite SHALL expose read-only fields. Field inspection SHALL identify its
type, owning property and available edit action.

#### Scenario: Edit both range fields

- **GIVEN** a writable Range property with value `12..27`
- **WHEN** a reader unfolds it and changes the fields to `40` and `50` in one draft
- **THEN** saving validates both fields together and the parent shows `40..50`
- **AND** cancelling or saving an invalid range leaves the stored value intact

#### Scenario: Choose a declared range from a field

- **GIVEN** a Range property whose allowed values are `12..27` and `40..50`
- **WHEN** a reader edits either endpoint and selects `40..50`
- **THEN** the editor submits that complete range through the property writer

### Requirement: Browse LSP commands by plugin

From the explorer or outline, `C` SHALL open read-only Commands grouped by provider. Rows SHALL show qualified command
IDs prefixed by `>` and any reason a command is unavailable. Pressing `p` SHALL inspect resolved properties, inherited
tags and their owners. Catalog rows and inspector references SHALL mark declarations that inherit `system.action` with
`@`. Browsing and selecting commands SHALL never execute them.

#### Scenario: Inspect Rust rename offline

- **WHEN** a reader presses `C` from the explorer, expands Rust, selects `>rust.rename` and presses `p` while the server
  is offline
- **THEN** the Commands row shows the unavailable reason and the standard property inspector shows the inherited LSP
  contract
- **AND** closing the inspector and pressing Esc in Commands restores the original explorer selection without starting a
  rename

#### Scenario: Return to a source selection

- **WHEN** a reader opens Commands from a selected method, browses a plugin and presses Esc in Commands
- **THEN** Ardent restores the original source outline selection

### Requirement: Preview a semantic rename from the source outline

The default `r` binding on a source outline node SHALL start the semantic rename command and open the new-name field
before contacting the action host or server. Submitting a name SHALL resolve the effective grant and prepare the rename
for review. Approval SHALL apply the reviewed edits through the shared action host. Canceling the prompt or preview
SHALL leave all files untouched.

#### Scenario: Request and cancel a rename

- **WHEN** a reader selects a granted method, presses `r` and enters a valid new name
- **THEN** the reader sees the proposed declaration and caller edits before any source write
- **AND** canceling the preview preserves every file

#### Scenario: Inspect individual replacements

- **WHEN** a reader expands a rename step in the outline or in an agent plan
- **THEN** the review groups replacements by file and enclosing node, with selectable rows for the range's starting line
  and column, old text and new text
- **AND** files and targets start folded. Expanding a file shows its folded targets on first opening
- **AND** the reader can fold each file or target independently, navigate the visible rows and approve the same edit

#### Scenario: Read a reason in the agent plan

- **WHEN** a reader unfolds an agent plan step for `@rust.rename`
- **THEN** the heading and the action row show the action ID with the same `@` prefix as other action IDs in agent plans
- **AND** a single-line reason that exceeds the available width occupies one row and ends in `…`
- **AND** the configured view-text key (default `v`) opens the full reason, and Esc returns to the selected reason row
- **AND** the shared text viewer leaves one cell between its contents and each side border

#### Scenario: Rename is unavailable

- **WHEN** the server lacks rename support or the selected method has no effective rename grant
- **THEN** submitting a name reports why semantic rename is unavailable and leaves source unchanged

### Requirement: Inspect a property's base and type

The inspector SHALL distinguish the property's prototype from its value type and let readers follow each link.

#### Scenario: Follow the two links of a deadline

- **WHEN** a reader inspects the deadline declaration with datetime enabled
- **THEN** its base opens `#datetime.date-property` and its type opens `#datetime.DateTime`
- **AND** the tag catalog exposes the same type entity

### Requirement: Handle input while work is pending

While a document loads, sync runs or an external service stalls, the browser SHALL continue to handle resize and the
keys available in the active context. A reader SHALL be able to quit without waiting for a project lock, an unanswered
prompt or a stalled service. On exit Ardent SHALL restore the terminal and reap its language servers, including those
with outstanding requests.

#### Scenario: Navigate while a format plugin is busy

- **GIVEN** a project sync is scanning a large Rust file and a Markdown outline is open
- **WHEN** the reader selects another visible node and resizes the terminal
- **THEN** the browser shows that node and fits the new size before the scan completes

#### Scenario: Quit while another process holds the project lock

- **WHEN** the reader quits from Explorer while startup or a refresh waits for the project lock
- **THEN** Ardent restores the terminal and exits while the other process still holds the lock

#### Scenario: Quit with an unresponsive language server

- **GIVEN** the language server has stopped reading requests or replying to them
- **WHEN** the reader quits the browser with Ctrl+C
- **THEN** Ardent restores the terminal and exits without a reply
- **AND** the language server process has exited and Ardent has collected its exit status

### Requirement: Display only current document results

A delayed open or refresh SHALL update only the document and revision that the browser still expects. Completing an
obsolete request SHALL leave the current document, focus and input intact. Changes observed during a sync SHALL remain
eligible for refresh after that sync.

#### Scenario: Open a second file before the first finishes

- **WHEN** the reader requests `slow.rs`, then opens `notes.md` before the Rust document finishes loading
- **THEN** the browser displays `notes.md` and accepts navigation there
- **AND** a later success or failure for `slow.rs` neither changes focus nor replaces the Markdown document

#### Scenario: Save a second revision during refresh

- **WHEN** an editor changes an open file after sync has read it and before the browser receives the result
- **THEN** the browser eventually shows the latest successful outline with its matching source without another save
- **AND** an older result cannot replace that revision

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

### Requirement: Distinguish commands from questions in the message bar

The first nonblank character of the current draft SHALL determine its destination. A leading `>` SHALL select command
input. The browser SHALL never submit such a draft as a question, including after lookup or validation fails. Other
nonblank text SHALL remain a question. Command input SHALL work without a hosted agent.

#### Scenario: Keep the opening gestures distinct

- **WHEN** the reader presses `>` on a selected outline node
- **THEN** the command menu opens for that selection
- **WHEN** the reader dismisses the menu, presses `:` and types `>`
- **THEN** the message bar offers command completions without running a command or opening Ask agent

#### Scenario: Edit the prefix

- **WHEN** the reader removes the leading `>` from `>create rust.fn --name reset` and submits the draft with an agent
  ready
- **THEN** the agent receives `create rust.fn --name reset` as a question and no command runs
- **WHEN** the reader submits `Why is x > y?` as a new question
- **THEN** the agent receives the entire question

#### Scenario: Work without an agent

- **GIVEN** the project browser has no hosted agent
- **WHEN** the reader submits a question
- **THEN** the bar explains that the agent is unavailable and keeps the draft editable
- **WHEN** the reader replaces it with a permitted command and presses Enter
- **THEN** the command starts without agent sign-in

### Requirement: Resolve a command on the selected target

The command line SHALL match the command menu for the selected node or property. Properties SHALL never fall back to
their owner’s commands. Enter SHALL accept a qualified ID or a unique final segment. With only a nonempty prefix and no
exact match, Enter SHALL do nothing. For missing, ambiguous or unavailable names the bar SHALL explain the problem, keep
the draft editable and run nothing.

#### Scenario: Disambiguate two commands

- **GIVEN** both `>alpha.rename` and `>beta.rename` apply
- **WHEN** the reader submits `>rename`
- **THEN** the bar names both choices and leaves the source and views unchanged
- **WHEN** the reader corrects the name to `>beta.rename` and presses Enter
- **THEN** only that command starts

#### Scenario: Keep an incomplete command editable

- **WHEN** the reader submits `>creat` while Create is highlighted as a completion
- **THEN** the draft, cursor and highlighted suggestion stay in place without a diagnostic, command or agent request
- **WHEN** the reader accepts the highlighted command with Tab
- **THEN** the line reads `>system.create` and waits for further input

#### Scenario: Run a command on one of two dates

- **GIVEN** a node has two populated writable dates, `⁘issue.due` and `⁘review.due`
- **WHEN** the reader submits `>nextDate` on the inline `⁘issue.due` row
- **THEN** only that date advances one day
- **WHEN** the reader submits `>datetime.previousDate` on `⁘review.due` in the property modal
- **THEN** only the second date moves back one day

#### Scenario: Reject an unavailable command

- **WHEN** the reader submits `>create rust.fn --name reset` on a read-only date whose owner permits creation
- **THEN** the bar reports that Create is unavailable on the property and keeps the text for correction
- **AND** the source, views and agent transcript remain unchanged

### Requirement: Complete the token at the cursor

The message bar SHALL suggest applicable commands, permitted child types, unused format flags and declared choices
directly above the input. Command titles and IDs SHALL use the menu’s two left-aligned columns. Tab SHALL insert the
selected completion without submitting or changing other tokens. In a question or empty draft Tab SHALL retain its
conversation shortcut. Discovery SHALL allow editing, resize and cancellation. Obsolete results SHALL have no effect.

#### Scenario: Align commands above the input

- **WHEN** the reader types `>` on a date that offers Next date and Previous date
- **THEN** both titles start in the same column and both qualified IDs start in the same column
- **AND** the last suggestion sits immediately above the input

#### Scenario: Complete a child type

- **GIVEN** the selected impl permits functions and excludes structs
- **WHEN** the reader types `>create rust.f --name reset` and places the cursor after `rust.f`
- **THEN** completion offers `rust.fn` and omits `rust.struct`
- **WHEN** the reader accepts `rust.fn` with Tab
- **THEN** the line reads `>create rust.fn --name reset` and no preview or write has occurred

#### Scenario: Complete either side of a quoted creation flag

- **WHEN** the reader presses Tab just before `=` in `--dec="Result<u32, E>"` or `"--dec=Result<u32, E>"`
- **THEN** the command bar replaces `--dec` with `--declared-type` and preserves the value and surrounding arguments
- **WHEN** the reader completes a declared value after `=` in a quoted assignment
- **THEN** the flag keeps its name and the completed value parses as one argument

#### Scenario: Complete a declared value while an agent request is pending

- **GIVEN** an applicable command declares a choice between `draft` and `ready for review`
- **WHEN** the reader selects `ready for review` with Tab in the command line
- **THEN** the bar inserts it as one argument and leaves the pending agent request untouched

#### Scenario: Cancel a lookup

- **WHEN** the reader resizes the terminal during discovery and presses Esc
- **THEN** the browser redraws and returns to the same selection, folds and scroll position
- **AND** a late result cannot reopen the bar, run anything or replace a newer draft

### Requirement: Supply command arguments and review edits

The browser SHALL accept whitespace-separated arguments and double-quoted strings containing spaces. After a creation
child type it SHALL accept only named flags. It SHALL keep supplied values, collect missing values through the command's
existing interactions and preserve all validation and approval checks. Invalid or extra arguments SHALL leave an
editable draft with a diagnostic. Cancellation, denial and stale targets SHALL leave source and views unchanged.

#### Scenario: Create a function with either spelling

- **WHEN** the reader submits `>create rust.fn --name reset` or `>system.create rust.fn --name reset` on an eligible
  inherent Rust impl
- **THEN** the Actions review shows the proposed insertion on the selected impl without asking for the name again
- **AND** the reader can page through the edit and press Esc to cancel
- **AND** the source stays unchanged until the reader approves the preview
- **WHEN** the reader approves
- **THEN** the shared create action inserts `fn reset() {}` once and the outline selects the new child after sync

#### Scenario: Supply only part of a command

- **WHEN** the reader submits `>create` on a parent with several permitted child types
- **THEN** the child type picker opens
- **WHEN** the reader cancels and submits `>create rust.fn` on that parent
- **THEN** the inline draft asks for the missing name

#### Scenario: Correct a stored value after supplying a missing format input

- **WHEN** the reader submits `>create rust.field --name items --priority bad` and enters `u32` at the type prompt
- **THEN** the command bar shows the error and restores the editable flags including `--declared-type u32`
- **WHEN** the reader corrects the priority and submits the command
- **THEN** the browser shows the proposed edit and waits for approval

#### Scenario: Rename with or without an argument

- **WHEN** the reader submits `>rust.rename` on an eligible declaration
- **THEN** the browser prompts for the new name
- **WHEN** the reader cancels and submits `>rust.rename calculate`
- **THEN** the browser opens review of the rename to `calculate` without prompting again

#### Scenario: Correct quoted input

- **GIVEN** an applicable command accepts one text argument
- **WHEN** the reader submits an unterminated quoted argument or an extra argument
- **THEN** the bar explains the error and preserves the draft without invoking the command
- **WHEN** the reader corrects the arguments to `"two words"` and submits
- **THEN** the command receives the single value `two words`

#### Scenario: Lose the original selection during completion

- **WHEN** a refresh replaces the target or revokes a grant before the reader submits a command
- **THEN** the browser rejects the stale choice and explains why
- **AND** no command runs on the replacement and no question reaches the agent

### Requirement: Choose and review a new parent from the outline

The outline SHALL show eligible destination node paths for the selected subtree and open the shared review before
reparenting. Review SHALL identify the source, destination, resulting path, warnings, visibility reasons and every
replacement grouped by file. Successful sync SHALL reveal the destination outline and select the moved node. Sibling
shortcuts SHALL retain their direct behavior.

#### Scenario: Review a cross-file Rust move

- **WHEN** a reader runs `>rust.move` from the command menu and chooses a tracked module root
- **THEN** the review shows removal, insertion, affected callers and any access changes before approval
- **AND** after approval and sync the destination file opens with the moved declaration selected

#### Scenario: Cancel while resolution is pending

- **WHEN** a reader dismisses the destination picker, cancels preparation or declines review
- **THEN** the original selection remains available and a late provider response cannot write files

#### Scenario: Reorder instead of reparenting

- **WHEN** a reader presses `Alt+j` or `Alt+k` with an eligible neighboring sibling
- **THEN** the subtree changes sibling position without opening a destination picker or requesting semantic review

### Requirement: Inspect effective and local property values

The Inspector SHALL distinguish the effective value on the property from the receiver's typed local `value` and the
effective `formula` on its declaration. Reading `value` again SHALL refer to the same local value and the Inspector
SHALL stop unfolding it. The Inspector SHALL distinguish an explicit clear from an inherited setting. Writable local
inputs SHALL retain their existing type, choice, permission and writer checks.

#### Scenario: Inspect a calculated value

- **WHEN** a property with local value 4 and formula `this.value * 2` is inspected
- **THEN** the property shows 8, its `value` row shows 4 and its `formula` row shows the expression
- **WHEN** the reader edits the writable local value to 5
- **THEN** the property shows 10 and the local row shows 5 without an additional nested `value` row
- **AND** a provider that exposes only a read-only result gains no writer

#### Scenario: Edit a union without taking ownership of inherited items

- **GIVEN** a node inherits `[a, b]` and contributes `[b, c]` to a union
- **WHEN** the reader inspects the property
- **THEN** the property displays `[a, b, c]` and its local editor contains only `[b, c]`
- **AND** the inherited contribution remains visible and the reader cannot delete `a` locally
- **WHEN** the reader deletes the local `b` and appends `d` inline
- **THEN** reopening shows `[a, b, c, d]` with local value `[c, d]`
- **WHEN** the reader clears the optional local contribution
- **THEN** only `[a, b]` remains visible and the provider is unchanged

### Requirement: Restore an inherited value or formula

Ardent SHALL offer `@restore-value` in the viewer and inline for a writable local override or explicit absence where the
writer can restore inheritance. The action SHALL remove the override, resolve the property again and retain its
declaration. It SHALL apply to the selected value or formula independently. A stale, unauthorized or invalid restore
SHALL leave all data unchanged.

#### Scenario: Restore from an empty row

- **WHEN** a reader clears an inherited optional priority with `x` and reopens its empty row
- **THEN** the reader can invoke `@restore-value` to see the provider's current priority
- **AND** the action becomes unavailable once no local override remains

#### Scenario: Restore the formula independently

- **WHEN** a reader clears `formula` on an editable declaration with a local list
- **THEN** its receivers use only their own contributions and the declaration shows an explicit clear
- **WHEN** the reader uses `@restore-value` on that formula row
- **THEN** the inherited formula reappears and local lists remain unchanged

#### Scenario: Recheck a restore before writing

- **WHEN** another session changes the local contribution, formula or write permission before restoration
- **THEN** the browser reports a stale edit and preserves the newer state

### Requirement: Inspect and edit tag requirements

The property list and inline rows SHALL mark each required property name with `*` under the existing visibility rules.
The Inspector SHALL distinguish local requirements from inherited ones and name every contributing tag. On an editable
tag the reader SHALL be able to add and remove qualified references in its local `requires` list. The effective list and
its formula SHALL be read-only.

#### Scenario: Inspect overlapping requirements

- **WHEN** a property is required by a base and a directly assigned tag through several paths
- **THEN** the reader sees one mark per displayed row and both contributors in the Inspector
- **WHEN** the reader removes one requirement
- **THEN** the mark remains and the Inspector shows the remaining contributor
- **WHEN** the reader removes the last requirement
- **THEN** both displays lose the mark and the value remains

### Requirement: Report missing values after tag assignment

Assigning a tag SHALL ask no domain questions.

#### Scenario: Assign a recurring tag

- **WHEN** the due date is missing
- **THEN** the tag remains assigned and the reader sees a missing date

#### Scenario: Assign recurrence to an existing task

- **WHEN** the reader assigns `#task.recurring` to a task with no date or explicit default
- **THEN** the assignment persists and the error outline identifies the missing date

### Requirement: Preserve node values when a tag gains a requirement

Adding a requirement SHALL change only the declaration.

#### Scenario: Require a property with a default

- **WHEN** 100 nodes lack the property
- **THEN** the reader sees the unsatisfied requirements and no node receives a local value

#### Scenario: Initialize a hundred issues

- **GIVEN** 100 issues lack priority and another two have valid local and inherited priorities
- **WHEN** the reader requires priority with a valid default of 5
- **THEN** Ardent writes only the declaration, reports 100 missing priorities and leaves both existing values untouched

#### Scenario: Resolve one missing value across several files

- **GIVEN** a required priority would exclude its intrinsic zero and no explicit default exists
- **WHEN** the reader adds the requirement across several files
- **THEN** the edit changes only the declaration and each affected node reports a missing priority without receiving a
  zero

### Requirement: Connect children in every foldable tree

In every foldable tree, the browser SHALL leave top-level rows free of connectors. It SHALL draw `├─` before a child
with a later sibling and `└─` before the last or only child. For each nested ancestor with a later sibling, the browser
SHALL continue `│` down that ancestor’s connector column. Other ancestor columns SHALL stay blank.

#### Scenario: Trace a directory through a nested branch

- **WHEN** a reader expands `src/` containing `render/` and `tree.rs`, then expands `render/` containing only `mod.rs`
- **THEN** Explorer shows `src/` without a connector, `├─▾ render/`, `│ └─mod.rs` and `└─tree.rs` in that order
- **AND** folding `render/` hides `mod.rs` and changes the directory prefix to `├─▸`

#### Scenario: Distinguish the last branch from its descendants

- **WHEN** the last child of an outline node has children of its own and the reader unfolds it
- **THEN** its elbow stays in place and the rows beneath it leave that elbow’s column blank
- **AND** its own children have connectors one level deeper

#### Scenario: Follow groups in catalogs and settings

- **WHEN** a reader unfolds a namespace in Tags or a provider in the Commands catalog
- **THEN** the last entry in that group has an elbow even if another group follows
- **WHEN** a reader opens Project Settings or User Settings and expands a provider
- **THEN** the provider has no connector and its child settings connect to it in display order

#### Scenario: Inspect nested properties and actions

- **WHEN** a reader unfolds a list in the Inspector or an action in the action list
- **THEN** the children show arms up to the final elbow, followed by their usual arrows or circles
- **AND** top-level group separators retain their existing layout

### Requirement: Determine connectors from the displayed hierarchy

The browser SHALL determine siblings after applying folds, visibility rules and inline rows, before limiting the tree to
the screen. It SHALL update connectors when the displayed hierarchy changes. Scrolling alone SHALL leave each row’s
connectors unchanged.

#### Scenario: Scroll past a parent

- **WHEN** a child fills the last line of a pane and a later sibling lies below the screen
- **THEN** the child has an arm
- **AND** scrolling its parent offscreen keeps the line through the child’s descendants until the sibling appears

#### Scenario: Fold children independently of inline properties

- **WHEN** a node shows one inline property followed by a child node
- **THEN** the property has an arm and the child has an elbow
- **WHEN** the reader folds the node with the property still open
- **THEN** the property gains an elbow and unfolding the node restores its arm

#### Scenario: Skip a hidden sibling

- **WHEN** the only node after a visible child under the same parent is an empty node hidden by the browser
- **THEN** the visible child has an elbow

### Requirement: Fit connectors into the existing indentation

The browser SHALL use muted connectors within the existing indentation, two terminal cells per level. It SHALL omit
outer levels first and draw only complete connectors. It SHALL preserve the columns of the selection cursor, fold
markers and labels. Wrapped lines SHALL continue the vertical guides for later siblings without repeating the arm or
elbow. Connectors SHALL leave selection, navigation, editing and text outside trees unchanged.

#### Scenario: Resize while editing

- **WHEN** a nested row has room for only one two-cell connector
- **THEN** the row keeps its own arm or elbow and omits the outer guides
- **AND** with less than two cells of indentation the row shows no connector
- **AND** the editing caret and dropdown still align with the value

#### Scenario: Page through a wrapped change

- **WHEN** a reader pages through a wrapped replacement in an edit preview or agent plan
- **THEN** only the first line of the row has an arm or elbow
- **AND** the active vertical guides and the selected row’s highlight continue even on a page starting mid-row
- **AND** folding a file hides the guides for its hidden targets

#### Scenario: Keep decoration out of content

- **WHEN** a reader browses a tree, opens a flat command menu, reads Source or views a plain-text transcript
- **THEN** only the tree receives connectors
- **AND** a connector never becomes part of a name, an editable value or the text of a proposed edit

### Requirement: Inspect effective rules and their owners

The Inspector SHALL distinguish local contributions from effective invariants and action preconditions. Each rule SHALL
show its owner, name, description, formula and message. A reader SHALL be able to follow a rule to its declaring entity
and inspect its base. Inherited rules, plugin declarations and the two union formulas SHALL be read-only.

#### Scenario: Follow an inherited rule

- **WHEN** a node reaches a rule through its base and an assigned tag
- **THEN** the Inspector lists it once and lets the reader open its owner and return to the same selection
- **AND** the reader can inspect `#system.rule` but cannot remove the inherited rule on the node

#### Scenario: Explain an unavailable action

- **WHEN** a granted action is unavailable because its period has not started
- **THEN** the action remains inspectable with the failed rule and message
- **AND** the reader cannot run it or override the failure by toggling `enabled`

### Requirement: Edit local rules in the Inspector

Readers SHALL be able to create, inspect, edit and delete project rules on their writable owners, including new
preconditions on inherited actions. Ardent SHALL validate the structure, owner and identity of the rule before saving.
It SHALL preserve an invalid project expression for repair. A failed invariant SHALL report a diagnostic. An invalid
precondition SHALL block its action. Canceling or a stale draft SHALL preserve the previous declarations and values.

#### Scenario: Create and revise an invariant

- **WHEN** a reader appends a local invariant, supplies its name, formula and message and saves
- **THEN** reopening the owner shows the rule and inheritors show its origin
- **WHEN** the reader edits the name, description, message or formula and saves a valid change
- **THEN** all affected Inspectors reflect the revised rule after refresh and reopen

#### Scenario: Strengthen a plugin action locally

- **WHEN** a reader adds a precondition to an inherited action on a project tag and the condition is false today
- **THEN** the valid declaration saves and the Inspector explains why the action is unavailable
- **WHEN** the reader removes that local rule and reopens the project
- **THEN** the original action, grantors and provider checks remain intact

#### Scenario: Refuse unsafe edits

- **WHEN** the reader submits a duplicate rule name on the same owner and action
- **THEN** the Inspector preserves the original declaration and leaves the draft correctable
- **WHEN** a saved invariant fails on a descendant in another file
- **THEN** Ardent reports the failure on the descendant and keeps the rule editable

#### Scenario: Another writer changed the rule

- **WHEN** the owner changes after the reader opens a rule for editing or deletion
- **THEN** the Inspector reports a stale draft and preserves the other writer's change

### Requirement: Repair a saved formula

A failed required or optional calculation SHALL leave the entity, local inputs and formula editable. The Inspector SHALL
identify the cause and the message bar SHALL show a count of detected errors. The browser SHALL use the outline pane to
show errors in the open document. It SHALL preserve the normal outline's folds when the reader dismisses the error
outline. Refresh SHALL clear repaired errors and retain unrelated errors.

#### Scenario: Count invalid stored values

- **GIVEN** an optional stored deadline contains invalid text
- **WHEN** the reader opens the document
- **THEN** the error outline lists that property once with the provider's reason and the editor retains the original
  text
- **AND** making the property required does not count the failure twice

#### Scenario: Show the error count

- **WHEN** the document has 14 errors and the active shortcut is `E`
- **THEN** the message bar shows `E: 14` in red at its right edge
- **AND** the count follows a remapped shortcut and remains visible without the shortcut while a draft blocks it
- **AND** the count disappears when the last error clears

#### Scenario: Keep the count visible while creating a node or choosing a command

- **GIVEN** the open document has three errors
- **WHEN** the reader chooses a node type, enters its name or opens the command menu
- **THEN** the message bar shows `Errors: 3` in red at the right edge when space permits
- **AND** help and menu text use the remaining width
- **WHEN** the reader cancels and returns to the outline
- **THEN** the count shows the active shortcut again

#### Scenario: Inspect a calculation that depends on a failed property

- **GIVEN** `review.total` reads `review.third`, which reads `review.second`, which reads `review.first`
- **AND** `review.first` divides by zero
- **WHEN** the reader opens `review.total` in the Inspector
- **THEN** the first line below the title reports the division by zero
- **AND** the next line shows `via review.third → review.second → review.first`
- **AND** sync reports the cause and path on the first line of the warning, before any source excerpt

#### Scenario: Inspect a required failure

- **GIVEN** one node has two invalid properties, another has a failed invariant and a third has no errors
- **WHEN** the reader presses `E` in the explorer, outline or source pane
- **THEN** the outline pane shows only the first two nodes, folded and in document order
- **AND** the source pane follows the selected node
- **WHEN** the reader unfolds the first node using the usual outline controls
- **THEN** its two invalid properties appear beneath it with their causes
- **WHEN** the reader selects one and presses Enter
- **THEN** the Inspector opens the selected property on that node for repair
- **AND** its cause remains visible even when earlier errors fill the message bar
- **AND** the Inspector shows the cause before any multiline formula excerpt
- **AND** local properties use their stored names such as `self.priority` in diagnostics and the error outline

#### Scenario: Use a personal Enter shortcut in the error outline

- **GIVEN** the reader binds Enter to the next row and `v` to inspection
- **WHEN** the reader unfolds a node in the error outline and presses Enter
- **THEN** the selection moves to the first failed property
- **AND** the hints show Enter for movement and `v` for inspection
- **AND** pressing `v` opens the selected property in the Inspector

#### Scenario: Show error shortcuts in the source pane

- **GIVEN** the error outline is open
- **WHEN** the reader focuses the source pane and shows the hints
- **THEN** the hints show the source pane's shortcuts for inspection and returning to the document
- **AND** the hints omit the unavailable shortcut for toggling properties
- **WHEN** the reader presses `q`
- **THEN** the error outline closes and the ordinary source pane hints return

#### Scenario: Dismiss the error outline

- **WHEN** the reader presses `E` or Esc in the error outline
- **THEN** the ordinary outline returns with its previous selection and folds

#### Scenario: Repair one of two formulas

- **GIVEN** two optional Integer formulas return `node.name` and an independent formula returns 7
- **WHEN** the reader opens the project
- **THEN** the Inspector reports both type errors, shows the independent 7 and offers the writable formulas for editing
- **WHEN** the reader changes one formula to `node.name.size()`, saves and reopens
- **THEN** that property shows the name length and the other error remains visible
- **AND** the repair preserves existing local contributions

#### Scenario: Correct a node-local draft without requirements

- **GIVEN** a node has a local Integer declaration and no local requirements
- **WHEN** the reader tries to save `node.name` as its formula
- **THEN** the editor identifies the incompatible String, saves the editable formula and marks its result invalid
- **WHEN** the reader supplies a valid Integer expression and saves
- **THEN** the new formula takes effect and survives reopening

#### Scenario: Block an edit that relies on a failed calculation

- **GIVEN** a precondition reads a failed optional property through a presence guard
- **WHEN** the reader tries to run the action
- **THEN** Ardent reports the failure and saves nothing, even if the guard permits a genuinely absent value
- **AND** the failed property cannot satisfy a requirement
- **WHEN** the reader repairs the formula and tries the action again
- **THEN** Ardent checks permissions and applicable preconditions again against current inputs

#### Scenario: A rule reads an invalid or ambiguous plugin value

- **WHEN** a rule reads a deadline that the provider cannot decode or that two entries supply
- **THEN** the read fails the rule even if a later operand makes the expression true
- **AND** skipping the read, testing key membership or inspecting the original view entries does not decode the deadline

#### Scenario: Inspect a project declaration error

- **WHEN** an unused project tag has an invalid rule
- **THEN** the error outline identifies its owner and cause even without an affected node
- **WHEN** the reader inspects the project section or a single declaration
- **THEN** the text viewer shows the full messages for that selection and wraps long lines
- **AND** Esc returns to the same row of the error outline

#### Scenario: Keep project errors consistent across formats

- **GIVEN** a project uses Rust and Markdown and an unused tag has an invalid computed property and precondition
- **WHEN** the reader switches from a Markdown file to a Rust file
- **THEN** the project section keeps both errors reported by sync and counts each once
- **AND** Markdown functions remain available for checking Markdown declarations
- **WHEN** the reader repairs one declaration
- **THEN** the project section and count retain only the other failure
