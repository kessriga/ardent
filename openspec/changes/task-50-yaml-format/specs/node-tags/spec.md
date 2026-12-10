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
`formula` for `index` SHALL be `listPosition(node)` and SHALL be visible when inspecting the property. The function
SHALL count list items under the same parent in source order from one. The tag SHALL supply `${item-label}` as its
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

## MODIFIED Requirements

### Requirement: Inspect structural node properties

The `#system.node` prototype SHALL declare an optional String property `content` and an optional Range property
`source-range`. Ardent SHALL use the format’s content value when supplied and the unwrapped Source passage otherwise.
For a source-backed node, `source-range` SHALL show zero-based byte offsets with an exclusive end. The primary
`system.node.edit-action` SHALL default to the single-line `@set-property system.root.name` action. A format MAY choose
another primary edit.

#### Scenario: Inspect a structural type and a mixin

- **WHEN** a reader inspects `#rust.fn` and then its contributing mixin `#rust.vis-item`
- **THEN** their types are `#system.node` and `#system.tag`, respectively
- **AND** both expose `system.tag.actions` and identify the mixin as the grantor of its visibility edit

#### Scenario: Keep a type's existing content visibility setting

- **WHEN** a project overrides `show-when-empty` on `markdown.paragraph.text` and installs the bundled component that
  supplies `system.node.content`
- **THEN** the paragraph keeps that visibility setting and other types use the shared default
- **AND** inspecting `system.node.content` opens its shared declaration and edits the `content` override on
  `#system.node`

#### Scenario: Read a source text value through an existing formula or template

- **WHEN** a formula, template or view plugin reads the former short name `text` on a bundled type that now supplies
  `system.node.content`
- **THEN** `text` and `content` both resolve to the format’s value
- **AND** an earlier component that still declares its own local `text` property keeps that declaration

#### Scenario: Inspect content on a leaf and a container

- **WHEN** a reader inspects a Markdown paragraph followed by a list
- **THEN** the paragraph shows its extracted text in `system.node.content` and the list shows the entire list
- **AND** an action instance with type `#system.action` inherits `system.tag.actions` without inheriting the structural
  content or primary edit properties

#### Scenario: Inspect a child without source syntax

- **WHEN** the reader inspects a project-only child
- **THEN** the child has no source range or source passage to supply as content

#### Scenario: Inspect the source range formula

- **WHEN** a reader inspects the declaration of `source-range`
- **THEN** the formula is `sourceRange(node)`
- **AND** it yields a Range with integer fields `start` and `end` for a source-backed node and no value for a
  project-only node
