# Node tags

## ADDED Requirements

### Requirement: Inherit a presentation label

`#system.node` SHALL declare optional string `label`. A type or assigned tag SHALL be able to supply a template for this
inherited declaration. Changing the template or its inputs SHALL preserve the node's intrinsic name, node path and
fingerprint when its source is unchanged. The inspector SHALL expose the declaration and the resolved value or
diagnostic.

#### Scenario: Decorate a service item

- **WHEN** the project assigns a tag with a label template to an item whose intrinsic name is `item`
- **THEN** the outline shows the expanded label, the inspector still shows `item` as its name, and existing references
  resolve to the same node

### Requirement: Supply reusable list item properties

`#utils.li` SHALL supply the read-only integer `index` and the string `item-label` with template `$name.$index`. The
index SHALL count list items under the same parent in source order from one. The tag SHALL supply `${item-label}` as its
default presentation label.

#### Scenario: Inspect and reorder list items

- **WHEN** the reader inspects an item preceded by one list item
- **THEN** its index is 2 even if the preceding item is folded or hidden
- **WHEN** the reader moves it ahead of that item and refreshes the outline
- **THEN** its index is 1 and its default label is `item.1`

### Requirement: Compose a label from a named direct child

`#utils.labeled` SHALL supply configurable string `key-name` and computed `key-value`. The latter SHALL read the scalar
content of exactly one direct child with the selected intrinsic name. A project tag SHALL be able to compose these
declarations with `#utils.li` and override the presentation template. Assignment to individual nodes SHALL be explicit.

#### Scenario: Change the project summary key

- **WHEN** a project defines `#service` with both utility tags, sets `key-name` to `name` and supplies
  `${item-label}: ${key-value}` as its label
- **THEN** an assigned item with fields `id: svc-1` and `name: api` displays `item.1: api`
- **WHEN** the user changes the project default for `key-name` to `id`
- **THEN** the item displays `item.1: svc-1` and retains its node path

#### Scenario: Recover the list presentation

- **WHEN** the chosen child is missing, several direct children have that name, or its value is a collection
- **THEN** the item uses its list label and the inspector identifies the reason the summary is unavailable
- **AND** moving a uniquely matching scalar child within its mapping preserves the summary
