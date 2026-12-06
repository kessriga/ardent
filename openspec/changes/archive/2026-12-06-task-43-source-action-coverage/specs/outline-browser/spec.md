# Argument inspection and entry

## MODIFIED Requirements

### Requirement: Inspect properties by contributor

The viewer SHALL show root values first and group top-level rows by contributor under labelled, nonselectable dotted
dividers. Unfolded properties SHALL omit dividers. Readers SHALL be able to unfold nonempty child and action lists.
Contributor sections and expanded tags SHALL show the same grants.

#### Scenario: Inspect an action choice

- **WHEN** the reader views an action in the expanded actions property or the action menu
- **THEN** the row shows the action name followed by its description
- **AND** each choice, including disabled choices, shows its target, arguments and declaring tags
- **AND** the arguments row lists names in order and unfolds to show their available details

#### Scenario: Inspect a declaration with inherited and own properties

- **WHEN** the reader opens a tag, property, action or argument with properties from more than one contributor
- **THEN** a nonselectable divider names each subsequent contributor, such as `#action` above its own properties
- **AND** moving between property rows skips the dividers

#### Scenario: Inspect a reviewed Rust function

- **WHEN** a reader inspects `fn observe` with type `rust.fn` and an assigned `review` tag derived from `issue`
- **THEN** its root name and type precede the divider for `#rust.fn`, followed by the divider for `#review`
- **AND** the review group includes both `issue.priority` and `review.priority`
- **AND** the first and last groups have no outside divider

#### Scenario: Unfold an action in place

- **WHEN** a reader unfolds `actions` and then `@set-property`
- **THEN** the action row reads `@set-property: Sets a source property on a node.` and its expanded fields have no
  dividers
- **AND** opening that action with `p` still separates its top-level fields by contributor

#### Scenario: Read a long description

- **WHEN** an action, argument or property declaration has a description that exceeds the width of its list row
- **THEN** the inline preview occupies one row and ends at a word boundary with `…`
- **AND** unfolding the entry reveals the full description with word wrapping, including on narrow terminals
- **AND** in the action menu, Enter on `@delete-node` opens deletion confirmation from either fold state

#### Scenario: Inspect the method’s available actions

- **WHEN** the reader expands the trait method’s actions
- **THEN** the allowed properties of `set-property` show `return-type` enabled and `visibility` disabled
- **AND** expanding `type: #rust.fn → actions` on that method also shows both grants, their arguments and each action’s
  enabled value for the method
- **AND** each argument row shows its name and available description. Inspecting that argument shows its required flag,
  value type and applicable constraint
- **AND** expanding its children reveals the actual parameter list and body

### Requirement: Follow an action or an allowed reference in the property viewer

In the property viewer, the inspect command (default `p`) SHALL open the selected action or argument's properties.
Inspecting a reference under an argument's `allowed-values` SHALL open the referenced tag or property declaration.
Closing each viewer SHALL restore the invoking row and folds. Inspection SHALL leave source unchanged.

#### Scenario: Follow visibility through a function's action

- **WHEN** a reader presses `p` on `set-property`, opens the `property` argument's `allowed-values`, selects
  `visibility` and presses `p`
- **THEN** the viewer shows the declaration of `rust.vis-item.visibility`
- **AND** closing it selects `visibility` in the open list, and closing the action viewer selects `set-property`

#### Scenario: Follow the type of a permitted child

- **WHEN** the reader presses `p` on `rust.fn` in the `child-type` argument's allowed values on a Rust impl
- **THEN** the viewer opens the `#rust.fn` tag declaration and closing it returns to that choice
- **AND** this navigation opens no creation draft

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
- **AND** the reader can move with `j`/`k` or Down/Up, choose with Enter, and dismiss the menu with Escape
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

### Requirement: Choose a constrained value

When editing a writable property or supplying a creation field, the browser SHALL offer a keyboard dropdown for Boolean
values, Tag references and explicit allowed values. The current value SHALL be selected if it is offered. Unrestricted
text fields SHALL keep the text editor. These dropdowns SHALL use the same borderless menu as the child-type field.

#### Scenario: Select a Boolean or Tag value

- **WHEN** the reader edits a Boolean property without a restriction
- **THEN** the dropdown offers `false` and `true`
- **AND** a Tag property without a restriction offers the known tag IDs
- **AND** an explicit restriction takes precedence, including an empty list that permits no selection
- **AND** a required property omits the empty string even if it appears in the declared choices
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
- **THEN** its type is `#argument`, its value type is Tag, and its allowed values include a reference to `#rust.fn`
- **WHEN** the reader chooses `rust.fn` in the action picker
- **THEN** the form requests the new function's `root.name` and displays its context-specific description, “The name of
  the function”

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
