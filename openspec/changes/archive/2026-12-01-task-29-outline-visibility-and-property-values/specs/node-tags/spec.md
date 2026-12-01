## ADDED Requirements

### Requirement: Inherited visibility of empty nodes

`#root` SHALL declare the Boolean property `show-when-empty` with a default of true. A node SHALL take its type's
effective default unless it has an explicit value for this property. The property SHALL govern how the browser displays
an empty node.

#### Scenario: An ordinary empty project child

- **WHEN** a project tag contributes an empty `review` child without a visibility override
- **THEN** the browser shows the child and its source preview is empty

#### Scenario: Override a type default on one node

- **WHEN** two empty nodes share a type whose visibility default is false and one node has an explicit true value
- **THEN** only the node with the explicit true value appears
