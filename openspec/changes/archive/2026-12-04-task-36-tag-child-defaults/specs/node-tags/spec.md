## ADDED Requirements

### Requirement: Inherit properties from a tag-defined child

A named direct child SHALL take an applicable project property default from its parent’s type or assigned tags. Defaults
SHALL merge per property in base-first order, followed by assigned tags in assignment order. A value explicitly stored
on a child SHALL take precedence, including false, zero or an empty string. A scoped empty-node default SHALL take
precedence over the child type’s default. Project member defaults SHALL apply only to children that declare those
members.

#### Scenario: Reuse the same child under different parents

- **WHEN** a parent tag supplies a description for its named `note` child
- **THEN** matching children with no local description receive that text, including children created later
- **AND** a child belonging to an unrelated parent retains its own description

#### Scenario: Retain an explicit visibility choice

- **WHEN** a function supplies `root.show-when-empty: true` for `params` and one empty parameter list has an explicit
  false
- **THEN** the browser hides that list and shows the other empty parameter lists under matching functions

## MODIFIED Requirements

### Requirement: Inherited visibility of empty nodes

`#root` SHALL declare the Boolean property `show-when-empty` with a default of true. A node SHALL use its explicit
value, then its parent tag’s default for the named child, then its type’s effective default. The property SHALL govern
how the browser displays an empty node.

#### Scenario: An ordinary empty project child

- **WHEN** a project tag contributes an empty `review` child without a visibility override
- **THEN** the browser shows the child and its source preview is empty

#### Scenario: Override a type default on one node

- **WHEN** two empty nodes share a type whose visibility default is false and one node has an explicit true value
- **THEN** only the node with the explicit true value appears
