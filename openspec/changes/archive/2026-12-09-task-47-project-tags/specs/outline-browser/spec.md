# Outline browser delta

## MODIFIED Requirements

### Requirement: Create a child through an inline draft

The default outline key for Create child SHALL be `o`. Create child SHALL open a temporary draft row beneath the
selected parent when at least one child type is permitted. The row SHALL select the sole available type automatically or
open a dropdown of permitted types anchored to the selection. It SHALL preview the chosen type and focus the first
outstanding property, if any. The draft SHALL stay local to the browser until the reader submits a complete request with
Enter.

#### Scenario: Name the function before committing the edit

- **WHEN** a reader invokes Create child on an inherent impl that permits only `rust.fn`
- **THEN** the draft appears under that impl with the name field focused
- **AND** typing `reset` and pressing Enter submits `create-node rust.fn reset` and selects the new child after sync

#### Scenario: Choose among permitted types

- **WHEN** several child types are permitted
- **THEN** the draft displays `child-type:` and aligns the dropdown with its value. The menu has a distinct background,
  a highlighted selection, one cell of horizontal padding, and no title or border.
- **AND** the reader can filter by typing, move with Ctrl+j/Ctrl+k or Down/Up, choose with Enter, and dismiss the menu
  with Escape
- **AND** the confirmed draft lists supplied values with the property viewer's circle glyph, with qualified owner labels
  where needed
- **AND** a complete preview leaves it ready for Enter without writing source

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

## ADDED Requirements

### Requirement: Browse tags in the outline

By default, `T` SHALL open the project's tag catalog in the outline pane. The outline SHALL show all available tags,
including unused tags, under foldable System, Project, and plugin groups. Each plugin group SHALL display the supplying
package name with dashes replaced by spaces and the first letter of each word capitalized. Normal outline navigation and
property inspection SHALL work on the corresponding rows. The reader SHALL be able to return to the source outline.

#### Scenario: Browse two packages with the same namespace

- **WHEN** a reader opens Tags in a project with the Markdown format plugin, the markdown-task view plugin and an unused
  project tag
- **THEN** expanding Markdown shows `#markdown.checkbox`, expanding Markdown Task shows `#markdown.task`, and expanding
  Project shows the unused tag
- **AND** folding one group hides its rows while the other expanded groups remain visible

#### Scenario: Distinguish project properties and actions by type

- **WHEN** a reader unfolds Project
- **THEN** a project tag whose type derives directly or indirectly from `#system.property` appears with `⁘`, one whose
  type derives from `#system.action` appears with `@`, and other project tags appear with `#`
- **AND** inspection, rename and delete resolve the selected tag by its full ID

#### Scenario: Sort entries inside a source group

- **WHEN** a reader unfolds a source group containing actions, properties and ordinary tags
- **THEN** the rows appear directly under the source, ordered by kind (actions, properties, tags) and then by full ID
  within each kind

#### Scenario: Unfold direct property declarations

- **WHEN** a reader unfolds a tag, property or action in the catalog
- **THEN** its children are exactly the properties declared on that entry, including additions from a project extension
- **AND** each child is a leaf whose property viewer opens the corresponding qualified declaration
- **AND** an entry with no direct declarations has no children, even if its prototypes supply properties

#### Scenario: Manage a definition using outline commands

- **WHEN** the reader presses `o` anywhere in the tag outline
- **THEN** Project unfolds and the new tag draft appears after its last tag, in view
- **WHEN** the reader completes the required fields and confirms
- **THEN** the new tag appears under Project even if no node carries it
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
- **THEN** the outline immediately shows both tags in assignment order, the node retains its type, and reopening
  restores both tags
- **AND** pressing `t` on a tag reference in the property viewer still opens its definition

#### Scenario: Create a shorter name inline

- **GIVEN** `#reviewer` exists and `#review` does not
- **WHEN** the reader types `review`
- **THEN** the first, selected choice is `Create #review`, followed by `#reviewer`
- **WHEN** the reader chooses creation
- **THEN** the required type field initially selects `#system.tag`. Enter accepts it, or the reader can select any
  existing tag
- **AND** the draft prompts for outstanding required properties as it does for a new child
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
