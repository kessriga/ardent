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

### Requirement: Inspect the type of the selected entity

The `properties.show_tag` action SHALL follow a displayed tag reference. Otherwise it SHALL open the selected entity’s
type. Esc SHALL restore the selected row.

#### Scenario: Follow a property, action, argument or child to its type

- **WHEN** a reader presses `t` on an ordinary property, an action entry or an argument entry
- **THEN** the viewer opens `#property`, `#action` or `#argument`, respectively
- **AND** pressing `t` on a fixed child opens its node type
- **AND** pressing `t` on `type: #markdown.checkbox` opens `#markdown.checkbox`

## MODIFIED Requirements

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

### Requirement: Inspect all properties on the selected node

On a node, `p` SHALL select its type and list its properties. The full viewer SHALL show every declared property,
including missing and empty values, regardless of `inline` or `show-when-empty`. The viewer SHALL show each inherited
declaration once for this node, keeping its qualified identity and edit target. Closing SHALL preserve selection, folds
and source position.

#### Scenario: Inspect hidden properties with inline rows closed

- **WHEN** a reader opens properties on a node with a type-supplied value and an effective visibility default
- **THEN** the node's list shows the supplied value and effective visibility default
- **AND** closing the viewer leaves the inline rows closed and the same node selected

#### Scenario: Inspect a node with no properties

- **WHEN** the reader opens the viewer on a node with only its type and visibility default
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

### Requirement: Unfold values in the property viewer

Right or `l` SHALL unfold a tag reference using the same definition, property order, values and edit targets as the `t`
key. The referenced definition SHALL be independent of the entity that contains the reference. Left or `h` SHALL fold
the row or select its parent. Foldable values SHALL show one state arrow and leaves one circle. Type values and
individual tag entries SHALL display `#` before the tag name. Each entry SHALL show only the tag reference.

#### Scenario: Compare a tag on two nodes

- **WHEN** a reader unfolds `type: #rust.fn` on a public function and on a private function
- **THEN** both show the same Rust function tag definition, including its action grants and declared children
- **AND** pressing `t` on either type row opens that same definition
- **AND** pressing `p` on the type row opens the declaration of `root.type`

#### Scenario: Follow an applied tag

- **WHEN** a reader unfolds `#review` in the tags list of a node with `review.reviewer` set to `Ada`
- **THEN** the unfolded rows show the definition of `#review`
- **AND** the node's own `#review` group shows `reviewer: Ada`
- **AND** folding the list returns to one tags row without changing the selected outline node

### Requirement: Inspect children contributed by a node’s tags

The `tag.children` property SHALL list the fixed children declared by a type or tag, including hidden children. Pressing
`p` on the list SHALL open its declaration. Pressing `p` on a child SHALL open its defaults in a tag definition or its
own properties on a concrete node. Esc SHALL return to that child in the list. Inspection SHALL preserve the outline
selection and source preview.

#### Scenario: Inspect an omitted Rust clause

- **WHEN** a reader opens `children → where` on `fn ping() {}`
- **THEN** the child has type `rust.where` and shows its effective `show-when-empty: false`
- **AND** a project override for this child changes the displayed effective value

#### Scenario: Inspect a project contribution

- **WHEN** a function carries `review` and the reader opens its fixed `review` child under `children`
- **THEN** the reader can inspect the child's type `node` and its own visibility value

#### Scenario: Inspect a struct with fields

- **WHEN** a reader inspects a struct with two fields that appear as ordinary outline children
- **THEN** its `children` row omits both fields and the outline still lists them

#### Scenario: Match a child by its declared name

- **WHEN** the outline identifies a numbered group of direct siblings as satisfying a required name
- **THEN** the reader can distinguish those nodes by their numbered labels and inspect each one's properties
- **AND** a group whose members all have anonymous fallback labels does not satisfy the declaration

### Requirement: Inspect properties by contributor

Root values SHALL stay unfolded without a separator. Other inherited properties SHALL appear once under the first direct
contributor that supplies them, starting with the subject’s type and continuing through its listed tags in order. Local,
view and computed rows SHALL retain their groups. Only top-level groups SHALL have selectable separators. The viewer
SHALL provide configurable bindings to toggle one group (Tab) or all groups with separators (Shift+Tab).

#### Scenario: Inspect an action choice

- **WHEN** the reader views an action in the expanded actions property or the action menu
- **THEN** the row shows the action name followed by its description
- **AND** each choice, including disabled choices, shows its target, arguments and declaring tags
- **AND** the arguments row lists names in order and unfolds to show their available details

#### Scenario: Fold the selected property's group

- **WHEN** a reader selects `final` in the `#tag` group of the `#action` definition and presses Tab
- **THEN** the group’s properties disappear and `>` selects its separator, which reads `#tag...`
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

- **WHEN** a reader inspects `fn observe` with type `rust.fn` and an assigned `review` tag derived from `issue`
- **THEN** both `issue.priority` and `review.priority` appear under the function's `#review` separator
- **AND** pressing `t` on the `#review` reference opens its definition with a separator for `#issue`
- **AND** unfolding that reference in place shows the same property values and order without separators

#### Scenario: Unfold an action in place

- **WHEN** a reader unfolds `actions` and then `@set-property`
- **THEN** the action row reads `@set-property: Sets a source property on a node.`
- **AND** the expanded rows include `tag.final` in the same order as opening the action with `p`
- **AND** the expansion and any further inline expansions show no separators

#### Scenario: Read a long description

- **WHEN** an action, argument or property declaration has a description that exceeds the width of its list row
- **THEN** the inline preview occupies one row and ends at a word boundary with `…`
- **AND** unfolding the entry reveals the full description with word wrapping, including on narrow terminals
- **AND** in the action menu, Enter on `@delete-node` opens deletion confirmation from either fold state

#### Scenario: Inspect the method’s available actions

- **WHEN** the reader expands the trait method’s actions
- **THEN** the allowed properties of `set-property` show `return-type` enabled and `visibility` disabled
- **AND** expanding `type: #rust.fn → actions` shows the action declarations of the tag
- **AND** each argument row shows its name and available description. Inspecting that argument shows its required flag,
  value type and applicable constraint
- **AND** expanding the method's own children reveals its fixed parameter list and body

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

- **WHEN** a reader opens the property list or a nested inspection with hints enabled
- **THEN** the footer shows the configured bindings for navigating, folding values, inspecting properties and tags,
  toggling one group or all groups, and closing the viewer
- **AND** during value entry it shows the active editor’s controls
- **AND** short windows give priority to property values and diagnostics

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
