## MODIFIED Requirements

### Requirement: Identify the subject of property inspection

The property viewer SHALL title each level with the selected subject followed by `properties`. It SHALL display the node
label for a concrete node, `⁘` before a qualified property name and `#` before a tag name. The viewer SHALL leave one
cell between the last body column and its right border when space permits. Esc SHALL restore the preceding selection
without a breadcrumb on screen.

#### Scenario: Follow a property through two levels

- **WHEN** a reader inspects the type of a Rust function and then its tag definition
- **THEN** the respective titles are `⁘root.type properties` and `#rust.fn properties`
- **AND** returning restores the previous selection and folds

### Requirement: Open a tag definition explicitly

The `properties.show_tag` action (default `t`) SHALL open the definition of the selected type or individual tag,
including tags with no values on the node. The definition SHALL show its description when present, extension
permissions, and declared properties and children. The children, properties and actions lists SHALL name their entries
directly. Its type row SHALL follow the tag hierarchy, and its tags row SHALL list the additional prototypes. Esc SHALL
restore the selection and folds.

#### Scenario: Switch between a value and its tag definition

- **WHEN** a reader presses `t` on the `review` tag
- **THEN** the definition shows which properties `review` declares, including declarations with no value on this node
- **AND** Esc restores the selected `review` row and its open or closed state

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

- **WHEN** a reader opens `⁘rust.vis-item.visibility properties` and sets `show-when-empty` to false
- **THEN** the inline list omits the row on functions without a written modifier and shows it on functions with one
- **AND** the full viewer keeps the visibility row, and a reader can fill it when the function grants that action

#### Scenario: Hide an empty property

- **WHEN** a project declaration has `show-when-empty: false`
- **THEN** the inline list omits unset values, empty strings and empty lists. Zero and false remain eligible for inline
  display
- **AND** the full viewer shows each declared property, and changing the display setting does not write a property value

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
- **THEN** the outline omits that action and the project host rejects a direct request for it

#### Scenario: Understand trait visibility

- **WHEN** a reader inspects a method in a trait implementation
- **THEN** its visibility property is present and its inherited `set-property visibility` action has `enabled` set to
  false
- **AND** the type's action grants still include `set-property visibility`

### Requirement: Inspect properties by contributor

The instance property viewer SHALL show root values first and group other rows by contributor. Each subsequent group
SHALL begin with a labelled dotted divider. Dividers SHALL be outside keyboard selection. The viewer SHALL show the
concrete children and inherited actions of the selected node, including disabled ones, as expandable lists where entries
exist. Expanding an instance action SHALL show its declared target, arguments and granting tags even when its enabled
value is false. Expanding the type or an assigned tag on an instance SHALL show the actions contributed by that tag with
the same contextual state and fields as in its contributor section.

#### Scenario: Inspect a reviewed Rust function

- **WHEN** a reader inspects `fn observe` with type `rust.fn` and an assigned `review` tag derived from `issue`
- **THEN** its root name and type precede the divider for `#rust.fn`, followed by the divider for `#review`
- **AND** the review group includes both `issue.priority` and `review.priority`
- **AND** the first and last groups have no outside divider

#### Scenario: Inspect the method’s available actions

- **WHEN** the reader expands the trait method’s actions
- **THEN** the list shows `set-property return-type` enabled and `set-property visibility` disabled
- **AND** expanding `type: rust.fn → actions` on that method also shows both grants, their arguments and each action’s
  enabled value for the method
- **AND** expanding its children reveals the actual parameter list and body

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

- **WHEN** a reader opens or closes the inline properties on a node
- **THEN** the node label and its tag suffixes keep their available width and appearance in both states
- **AND** the visible property rows show which lists are open

## ADDED Requirements

### Requirement: Present Rust function bodies at their own indentation

When the reader selects a written Rust function body, the source pane and its multiline editor SHALL show the statements
between its outer braces at body-relative indentation. Nested blocks SHALL retain their relative indentation. Saving
SHALL restore the surrounding layout and preserve source outside the body. Saving an unchanged draft SHALL preserve its
exact source bytes. The presentation SHALL preserve significant whitespace inside multiline string literals.

#### Scenario: Edit a method inside an indented implementation

- **WHEN** a reader selects a method’s body and opens its editor
- **THEN** the first top-level statement starts at the left margin, and an empty body opens as empty text
- **AND** a statement added at the left margin is saved at the method body’s indentation in the file
- **AND** selecting the enclosing method still shows its declaration and braces
