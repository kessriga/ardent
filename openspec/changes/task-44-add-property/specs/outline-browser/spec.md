## ADDED Requirements

### Requirement: Add a declaration from the property viewer

The property viewer SHALL provide `@add-property` for the node or tag inspected at its current level. The action SHALL
take no arguments. Its default key SHALL be `o`. The draft SHALL require `root.name` and `property.value-type` on the
new `#property` declaration and allow the reader to specify allowed values. The viewer SHALL place the draft and the
saved row last in the owner's group, including when this is its first declaration.

#### Scenario: Declare a property while an inherited row is selected

- **WHEN** a reader viewing the concrete function `parse` selects an inherited row and presses `o`
- **THEN** the draft appears in the group for `parse` and asks for the property's name and value type
- **AND** saving `review-note` as a string leaves its empty row at the bottom of that group
- **AND** a sibling function with the same type and tags has no such row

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

The property viewer SHALL let readers edit the description, inline visibility, empty visibility, required flag and
inherit-value flag of properties declared in project configuration or directly on a node. Reference properties SHALL
also offer a target-tag setting. Editing an inherited declaration SHALL update its owner. A final owner SHALL still
permit changes to these settings.

#### Scenario: Change inheritance from a function

- **GIVEN** `review.priority` has the prototype value 3 and two functions carry `review`
- **WHEN** a reader inspects that declaration from either function and changes `inherit-value` to false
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

- **GIVEN** a project tag or an outline node declares a property with fixed choices
- **WHEN** a reader selects `allowed-values` in the declaration viewer and presses `e`
- **THEN** the list stays read-only and the viewer preserves its items and their order
- **AND** editing the property value still offers the declared choices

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
