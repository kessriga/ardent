## ADDED Requirements

### Requirement: Inspect children contributed by a node’s tags

When the reader unfolds a node's type or an assigned tag, the property viewer SHALL list the tag’s effective property
declarations under `properties` and its required direct children under `children`. A matching child SHALL unfold to its
own property values, including its type and effective `show-when-empty`. The reader SHALL be able to inspect a child
that the outline hides. Selection and source preview SHALL stay on the original node.

#### Scenario: Inspect an omitted Rust clause

- **WHEN** a reader opens properties on `fn ping() {}` and unfolds `type: rust.fn`, `children` and `where`
- **THEN** the viewer shows `type: rust.where` and `show-when-empty: false` for the hidden child
- **AND** if the project overrides that value for this child, the viewer shows the effective value

#### Scenario: Inspect a project contribution

- **WHEN** a function carries `review` and the reader follows that assigned tag to its source-less `review` child
- **THEN** the child shows type `root` and its own visibility value

#### Scenario: Match a child by its declared name

- **WHEN** the outline identifies a numbered group of direct siblings as satisfying a required name
- **THEN** the reader can distinguish those nodes by their numbered labels and inspect each one's properties
- **AND** a group whose members all have anonymous fallback labels does not satisfy the declaration
