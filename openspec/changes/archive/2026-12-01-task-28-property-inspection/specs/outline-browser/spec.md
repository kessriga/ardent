# Inspect all properties on the selected node

## MODIFIED Requirements

### Requirement: Inspect all properties on the selected node
On a node, `p` SHALL open a modal showing each supplied name and value, including its non-inline immutable type, and
select the first row. Both lists SHALL visit the type first, then tags in assignment order, visiting bases left to right
before their own members. Each declaration appears once. Stored view and computed rows follow. Esc SHALL return to the
same node and preserve inline expansion, branch folds and source reading position.

#### Scenario: Inspect hidden properties with inline rows closed

- **WHEN** the reader presses `p` on a node with one inline property and two non-inline properties including its type
- **THEN** the modal shows all three rows in order and selects the first
- **AND** closing the modal leaves the inline rows closed and the same node selected

#### Scenario: Inspect a node with no properties

- **WHEN** the reader opens the modal on a node with only its type and presses the edit key
- **THEN** the modal shows the read-only type, the edit key keeps it selected and Esc returns to the node

#### Scenario: Trace the example checkbox's property order

- **WHEN** the reader opens the property list for the example checkbox with urgent and review tags
- **THEN** the rows show type, tags, checked, issue priority, review priority and deadline in that order
- **AND** the inline list shows the visible rows in the same relative order

## ADDED Requirements

### Requirement: Inspect a selected property declaration

The show-properties action SHALL open the selected row's declaration from inline property selection or the property
modal. The inspector SHALL show the declaration's type, any description, its value type and inline visibility. Esc SHALL
restore the preceding selection. Repeated inspection SHALL terminate when it would revisit the same declaration.

#### Scenario: Inspect an inherited priority and return

- **WHEN** a reader selects review.priority, presses the show-properties key, and then presses Esc
- **THEN** they see its Integer declaration metadata and return to the same review.priority row
- **AND** inspection preserves the value on the node
