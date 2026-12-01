# Tags in the outline and property editor

## MODIFIED Requirements

### Requirement: Inspect all properties on the selected node

In outline node navigation, the browser SHALL bind `p` by default to open a modal listing every property supplied for
the selected node, in the order supplied, including properties omitted inline. The modal SHALL show each name and value,
select the first row and include the immutable type among the non-inline properties. Esc from the list SHALL restore
outline focus on the same node, preserving inline expansion, branch folds and the source reading position.

#### Scenario: Inspect hidden properties with inline rows closed

- **WHEN** the reader presses `p` on a node with one inline property and two non-inline properties including its type
- **THEN** the modal shows all three rows in order and selects the first
- **AND** closing the modal leaves the inline rows closed and the same node selected

#### Scenario: Inspect a node with no properties

- **WHEN** the reader opens the modal on a node with only its type and presses the edit key
- **THEN** the modal shows the read-only type, the edit key keeps it selected and Esc returns to the node

## ADDED Requirements

### Requirement: Colored additional tag labels

The browser SHALL append each additional tag once after the displayed node label in its own color, in assignment order.
It SHALL omit the type tag from the suffix. A node with no additional tags SHALL have no suffix. Suffixes SHALL preserve
the theme's node label color and the selection marker.

#### Scenario: Read two tags on a checkbox

- **WHEN** the example's second checkbox carries `[urgent, review]` in red and blue
- **THEN** the outline displays `item.2 #urgent #review` with a red `#urgent` and blue `#review`
- **AND** the first checkbox shows `item.1` and neither suffix includes `#markdown.checkbox`

### Requirement: Distinguishable property labels

Property rows SHALL show the local name when it uniquely identifies a declaration on the node. For a collision they
SHALL use the shortest trailing segments of the declaration-qualified paths that distinguish the properties. Selection,
refresh and saves SHALL use the declaration identity even when a label changes. The modal SHALL allow edits to existing
writable custom values and show the type and tag assignments read-only.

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
