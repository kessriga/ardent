## MODIFIED Requirements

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

### Requirement: Inspect the type of the selected entity

The `properties.show_tag` action SHALL follow a displayed tag reference. Otherwise it SHALL open the selected entity’s
base. Esc SHALL restore the selected row.

#### Scenario: Follow a property, action, argument or child to its type

- **WHEN** a reader presses `t` on an ordinary property, an action entry or an argument entry
- **THEN** the viewer opens `#system.property`, `@system.action` or `#system.argument`, respectively
- **AND** pressing `t` on a fixed child opens its node base
- **AND** pressing `t` on `base: #markdown.checkbox` opens `#markdown.checkbox`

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

### Requirement: Unset a selected property value

The browser SHALL expose `@unset-value`, bound by default to `x` on a property row in the property viewer and inline. It
SHALL save the declaration’s default, or its base’s default, as a local value through the owning writer. The action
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
qualified name with or without a leading `#`. Enter on an existing choice SHALL append the tag to the node's direct
assignments and refresh the outline immediately. A valid unused name SHALL offer creation even when longer names match.

#### Scenario: Assign an existing tag

- **WHEN** the reader presses `t`, types `#review` and confirms the existing `#review` on a node carrying `#urgent`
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
- **AND** the draft prompts for outstanding required properties as it does for a new child
- **WHEN** the reader completes the draft
- **THEN** the new tag and its assignment appear immediately and survive reopening
- **AND** cancelling before submission leaves both the catalog and the node as they were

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

## ADDED Requirements

### Requirement: Inspect a property's base and type

The inspector SHALL distinguish the property's prototype from its value type and let readers follow each link.

#### Scenario: Follow the two links of a deadline

- **WHEN** a reader inspects the deadline declaration with datetime enabled
- **THEN** its base opens `#datetime.date-property` and its type opens `#datetime.DateTime`
- **AND** the tag catalog exposes the same type entity
