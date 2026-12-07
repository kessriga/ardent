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
