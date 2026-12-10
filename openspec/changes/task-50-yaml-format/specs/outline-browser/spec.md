# Outline browser

## MODIFIED Requirements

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
- **THEN** a project tag whose type derives directly or indirectly from `#system.property` appears with `⁘`, one whose
  type derives from `#system.action` appears with `@`, and other project tags appear with `#`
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

### Requirement: Inspect properties by contributor

The inspector SHALL show every declared property, including empty ones. Root values SHALL stay unfolded without a
separator. Other inherited properties and formulas SHALL appear once under the first direct contributor, starting with
the type and then its tags in order. Local and view rows SHALL retain their groups. Only top-level groups SHALL have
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

- **WHEN** a reader inspects `fn observe` with type `rust.fn` and an assigned `review` tag derived from `issue`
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
- **AND** expanding `type: #rust.fn → actions` shows the action declarations of the tag
- **AND** each argument row shows its name and available description. Inspecting that argument shows its required flag,
  value type and applicable constraint
- **AND** expanding the method's own children reveals its fixed parameter list and body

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

## ADDED Requirements

### Requirement: Select the effective presentation label

The browser SHALL use the resolved nonempty `system.node.label`. An empty presentation SHALL show the ordinary outline
label. Templates SHALL continue to expand the reserved `$label` as the ordinary label. A failed child summary on a list
item SHALL fall back to its item label and identify the failed property in the inspector.

#### Scenario: Clear the presentation

- **WHEN** the effective presentation is empty
- **THEN** the row shows the ordinary outline label and selecting it opens the same source

#### Scenario: Inspect an unrestricted argument

- **WHEN** a reader inspects an action argument whose type allows any value
- **THEN** its declared `allowed-values` row appears empty

#### Scenario: Inspect a property with a stored value

- **WHEN** a reader inspects a property that has neither a formula nor a template
- **THEN** all declared rows appear, including an empty `formula` and unset constraint rows

#### Scenario: Inspect a reference target restriction

- **WHEN** a reader unfolds `value-type` on a Reference or List of Reference property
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

## REMOVED Requirements

### Requirement: Edit property definitions on the selected node

**Reason**: The selected node displays its inherited calculated values. Their definitions belong to the supplying tag.
**Migration**: None.
