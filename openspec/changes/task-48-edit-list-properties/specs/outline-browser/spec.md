# Property editing in the browser

## MODIFIED Requirements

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

- **WHEN** a reader opens the formula `21` in Vim Normal mode and types `xr4`
- **THEN** the draft contains `4` and the block cursor rests on it
- **AND** pressing `i` shows a vertical bar before `4` and Esc restores the block cursor
- **AND** `x` and `r` operate on one grapheme and preserve line breaks
- **AND** pressing Esc after `r` leaves the text intact and the draft open in Normal mode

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
- **AND** inspecting `root.tags` shows `List<Tag>` and `allowed-values: []`. The picker offers current tags, including
  newly declared ones
- **AND** a required property omits the empty string even if it appears in the declared choices
- **AND** an unset constrained String has a blank value inline and in the viewer. Editing it shows its choices. Saving a
  permitted empty String displays `(empty)` after saving and reopening
- **AND** Enter accepts the highlighted option and Esc cancels the draft without writing

### Requirement: Edit a project property declaration

The property viewer SHALL let readers edit the name, description, inline visibility, empty visibility, required flag,
fixed choices and inherit-value flag of properties declared in project configuration or directly on a node. Reference
properties SHALL also offer a target-tag setting. Editing an inherited declaration SHALL update its owner. A final owner
SHALL still permit changes to these settings.

#### Scenario: Rename a property

- **WHEN** a reader edits the name of a project or node-local declaration and saves a valid unused name
- **THEN** the viewer follows the renamed declaration and existing values and ownership markers keep their meaning after
  reopening
- **AND** a name collision preserves both declarations and their values

#### Scenario: Change inheritance from a function

- **GIVEN** `review.priority` is optional, has the prototype value 3 and two functions carry `review`
- **WHEN** a reader inspects that declaration from either function and confirms changing `inherit-value` to false
- **THEN** functions without a local value show an empty priority and a function's own priority remains visible
- **AND** the review tag retains its value of 3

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

- **WHEN** the reader presses the default edit key `e` on a source property
- **THEN** that row stays selected and no editor opens
- **AND** editing a configured formula opens its existing formula editor above the list

#### Scenario: Correct a rejected value

- **WHEN** a writable stored row's editor rejects a draft
- **THEN** the reader can see the reason and correct the draft even in a four-row terminal
- **AND** saving a valid replacement returns to the same modal row with its updated value

#### Scenario: Refresh the available actions after a property edit

- **WHEN** saving a property refreshes the selected node and the browser has already loaded its actions
- **THEN** the viewer keeps displaying those actions until discovery returns the current list
- **AND** saving or unsetting through a cached action waits for current availability

#### Scenario: Show a formula error once

- **WHEN** the formula editor rejects a draft opened from the property list
- **THEN** the reason appears once in the bottom message bar and the formula stays editable

#### Scenario: Select a list summary

- **WHEN** the selected property contains a list wider than the modal
- **THEN** its summary occupies one row and unfolding it reveals the individual entries

#### Scenario: Discover the property window controls

- **WHEN** a reader opens the property list or a nested inspection with hints enabled
- **THEN** the footer shows the configured bindings for navigating, folding values, inspecting properties and tags,
  toggling one group or all groups, and closing the viewer
- **AND** during value entry it shows the active editor’s controls
- **AND** short windows give priority to property values and diagnostics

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
- **THEN** the property viewer shows a single row ending in `...`, including after selection or expansion
- **AND** in the action menu, the preview ends at a word boundary with `…` and unfolding the entry reveals the full
  description with word wrapping
- **AND** in the action menu, Enter on `@delete-node` opens deletion confirmation from either fold state

#### Scenario: Inspect the method’s available actions

- **WHEN** the reader expands the trait method’s actions
- **THEN** the allowed properties of `set-property` show `return-type` enabled and `visibility` disabled
- **AND** expanding `type: #rust.fn → actions` shows the action declarations of the tag
- **AND** each argument row shows its name and available description. Inspecting that argument shows its required flag,
  value type and applicable constraint
- **AND** expanding the method's own children reveals its fixed parameter list and body

### Requirement: Preview a node path in one row

The property viewer and action picker SHALL display a collapsed node path on one row. If the path exceeds the available
width, the preview SHALL retain the visible prefix and end with `...` in the viewer or `…` in the action picker.
Unfolding the row SHALL make the complete path available.

#### Scenario: Select a move with a long path

- **WHEN** the reader selects a long node path in the property viewer or a placement in the move action picker
- **THEN** selection keeps the path on one row, unfolding allows the reader to page across it in the property viewer or
  read it in full in the picker, and folding restores the preview
- **AND** choosing a placement uses its full node path

## ADDED Requirements

### Requirement: Display list property values in square brackets

The viewer and inline rows SHALL show list items in order inside square brackets. An empty list SHALL show `[]`. Long
summaries SHALL follow the single-line truncation rule.

#### Scenario: View assigned tags and their allowed values

- **GIVEN** a node has the tags `urgent` and `review`
- **WHEN** the reader views its properties
- **THEN** the assigned tags appear as `[#urgent, #review]`
- **AND** an unrestricted declaration shows `[]` for its allowed values

### Requirement: Edit a writable list in the property viewer

The viewer SHALL unfold writable lists and fixed choices into typed rows. On an item, `e` SHALL edit that occurrence and
`d` (delete-property) SHALL remove it. Both SHALL preserve the order and values of other items. On a list header or
anywhere inside a list, `@append-list-item` SHALL append to the nearest enclosing list if it is writable. The viewer and
inline rows SHALL bind `a` to `@append-list-item` and `o` to `@add-property` by default.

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
- **THEN** the writable list is empty and can accept another first item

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

### Requirement: Unset a selected property value

The browser SHALL expose `@unset-value`, bound by default to `x` on a property row in the property viewer and inline. It
SHALL save the declaration’s default, or its type’s default, as a local value through the owning writer. The action
SHALL be unavailable for required or read-only properties. The declaration remains available for another edit.

#### Scenario: Use a type default

- **WHEN** the declaration supplies no other default
- **THEN** Lists and Strings become empty, numbers become zero, Booleans become false, and Tags and References have no
  selection
- **WHEN** a restriction excludes the default
- **THEN** the editor reports the restriction and preserves the existing value

#### Scenario: Unset a scalar or list

- **WHEN** a reader unsets an inherited optional integer inline, reopens the viewer and inspects the property
- **THEN** the node owns the integer zero and its prototype retains its original value
- **WHEN** the reader unsets the optional fixed choices on a required String property
- **THEN** the property still requires a String and accepts a previously unlisted String
- **WHEN** the reader tries the same action on the required String itself or on a computed row
- **THEN** the stored values stay intact

#### Scenario: Restore visibility

- **WHEN** a reader presses `x` on an optional `show-when-empty` setting with value false
- **THEN** the declaration owns the Boolean true and a later prototype edit preserves that setting

#### Scenario: Clear a tag color and retain required settings

- **WHEN** a reader unsets the color of a project tag and reopens the viewer
- **THEN** its labels use the existing uncolored style and its color row accepts another edit
- **WHEN** the selected setting is `required`, `inline`, `inherit-value` or `enabled`
- **THEN** its Boolean value is required and the unset action is unavailable

### Requirement: Preview the effects of a property edit

An edit that would exclude a saved choice SHALL show its number of uses and offer replacement with a remaining eligible
choice or cancellation. Changing `inherit-value` to false SHALL require confirmation when entities would lose an
inheritance link. The warning SHALL name the declaration, count only the entities that will detach and explain that
re-enabling inheritance will not reconnect them. Inline and viewer edits SHALL use the same effects and confirmation
rules.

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
- **WHEN** a reader switches off inheritance
- **THEN** the warning counts two entities and offers cancellation before any write
- **WHEN** the reader confirms
- **THEN** those two entities own empty values for an optional property, or local copies of their current values for a
  required property, and the third keeps its value
- **WHEN** an edit to the flag would unlink zero entities
- **THEN** the reader can save without an unlink warning

### Requirement: Inspect and edit a value type's settings

The property viewer SHALL unfold a declaration's `value-type` when the type exposes settings. The reader SHALL be able
to edit or clear an optional setting on a writable declaration and inspect the same settings on a read-only one.

#### Scenario: Edit Integer settings from the property viewer

- **WHEN** the reader inspects an Integer or List of Integer declaration and unfolds `value-type`
- **THEN** the viewer shows `min` and `max`, including when both are empty
- **WHEN** the reader sets both bounds, clears one with `x` and reopens the viewer
- **THEN** the remaining bound still applies
