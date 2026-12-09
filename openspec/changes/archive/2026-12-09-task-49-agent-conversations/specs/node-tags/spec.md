# node-tags delta

## MODIFIED Requirements

### Requirement: Inspect structural node properties

The `#system.node` prototype SHALL declare optional String properties `content` and `source-range`. Ardent SHALL use the
format’s content value when supplied and the unwrapped Source passage otherwise. For a source-backed node,
`source-range` SHALL show zero-based byte offsets with an exclusive end. The primary `system.node.edit-action` SHALL
default to the single-line `@set-property system.root.name` action. A format MAY choose another primary edit.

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
