## ADDED Requirements

### Requirement: Omit empty rows from outline navigation

The browser SHALL omit an empty node when its effective `show-when-empty` value is false. A node with source content, an
assigned tag, an authored value other than the visibility control, or a visible child SHALL remain reachable. The tree
and its navigation actions SHALL use the same visible rows. Filtering SHALL preserve the underlying node paths,
references, computed inputs and source ranges.

#### Scenario: Navigate a function containing only a return type

- **WHEN** a reader unfolds a function with a written return type, empty parameter list and empty body
- **THEN** the first visible child is `return` and sibling navigation skips the hidden parts

#### Scenario: Reach a project contribution on an empty part

- **WHEN** a project tag on an otherwise empty `body` adds a visible child
- **THEN** the browser shows `body` and the reader can reach that child

### Requirement: Unfold values in the property viewer

In the property viewer, the reader SHALL be able to unfold a tag reference to its definition or a list of tags to its
members in assignment order. Right or `l` SHALL unfold a row and left or `h` SHALL fold it or move to its parent. The
declaration inspection action SHALL continue to open the selected property's declaration. Plain scalar values SHALL be
leaves. Traversal SHALL terminate when following a tag would revisit an ancestor.

#### Scenario: Inspect the value of the type property

- **WHEN** a reader selects `type: rust.fn` in the property viewer and presses `l`
- **THEN** the viewer shows the Rust function tag's metadata, including both extension permissions and its declared
  children
- **AND** pressing `p` on the type row still opens the declaration of `root.type`

#### Scenario: Follow two applied tags

- **WHEN** a node carries `urgent` and `review` and a reader unfolds its tags
- **THEN** each tag occupies a separate row in assignment order and unfolding `review` shows that tag's own definition
- **AND** folding the list returns to one tags row without changing the node selection

## MODIFIED Requirements

### Requirement: Inspect all properties on the selected node
On a node, `p` SHALL open a modal showing each supplied name and value, including its non-inline immutable type and
effective `show-when-empty`, and select the first row. Both lists SHALL visit the type first, then tags in assignment
order, visiting bases left to right before their own members. Each declaration appears once. Stored view and computed
rows follow. Esc SHALL return to the same node and preserve inline expansion, branch folds and source reading position.

#### Scenario: Inspect hidden properties with inline rows closed

- **WHEN** the reader presses `p` on a node with one inline property, its type and its visibility default
- **THEN** the modal shows all three rows in order and selects the first
- **AND** closing the modal leaves the inline rows closed and the same node selected

#### Scenario: Inspect a node with no properties

- **WHEN** the reader opens the modal on a node with only its type and visibility default and presses the edit key
- **THEN** the modal shows the read-only type and visibility default, the edit key keeps it selected and Esc returns to
  the node

#### Scenario: Trace the example checkbox's property order

- **WHEN** the reader opens the property list for the example checkbox with urgent and review tags
- **THEN** the rows show type, tags, show-when-empty, checked, issue priority, review priority and deadline in that
  order
- **AND** the inline list shows the visible rows in the same relative order

