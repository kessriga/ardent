# Action properties

## MODIFIED Requirements

### Requirement: Inspect the properties of an action

Every action SHALL have type `#action`, whose type is `#tag` and whose ancestors include `#root`. Its common properties
SHALL include Boolean `enabled`, `granted-by` (tag references) and `arguments` (ordered argument instances). The sole
argument of `create-node`, `child-type`, SHALL be required and take one Tag reference. The required `property` selector
SHALL take one qualified property declaration reference. Each selector SHALL expose its choices in `allowed-values`.

#### Scenario: Inspect a property inherited through the action's type and tags

- **WHEN** a reader inspects `@set-property`
- **THEN** the inspector shows `tag.final` through `#action` and `#tag`
- **AND** it shows property declarations reached through every entry in `tags` at each level, including optional entries
- **AND** multiple paths to the same qualified declaration produce one row

#### Scenario: Inspect inherited and local grants on a Rust function

- **WHEN** the reader inspects `set-property` on a Rust function
- **THEN** its properties include its root name and type, common action properties and the property selector with its
  allowed references
- **AND** the choices identify `root.name` from `#root`, `rust.vis-item.visibility` from `#rust.vis-item` and
  `rust.fn.return-type` from `#rust.fn`

#### Scenario: Inspect a move with several eligible placements

- **WHEN** a reader opens the properties of a move action
- **THEN** the inspector shows its grant, enabled state, target node path and argument declarations
- **AND** the action picker lists the eligible direction-and-sibling pairs

#### Scenario: Inspect an action with no arguments

- **WHEN** the reader inspects the properties of `delete-node`
- **THEN** its `arguments` value is an empty list
- **AND** its description explains that deletion removes the selected node and all its descendants from the source file,
  without separate `signature` or `scope` rows

### Requirement: Describe entities and property declarations

The sole root `#root` SHALL declare an optional String property named `description`. Each entity owns its description. A
property declaration SHALL have immutable type `property`. The predefined `#property` SHALL have type `#tag` and declare
`value-type` and Boolean `inline`. The latter opts a property into inline display. The inherited `show-when-empty` flag
determines whether an inline property appears beneath the node when empty. The full property viewer SHALL show empty
properties.

#### Scenario: Describe a property inherited along two paths

- **WHEN** a node inherits a described integer priority from a common base through two tags
- **THEN** its priority declaration has type `property`, value type Integer and its own visibility and description
- **AND** the node's description and priority value remain independent from that declaration

### Requirement: Built-in tag hierarchy

The type of `#node` SHALL be `#tag`, whose type is `#root`. The root SHALL have no type. Structural format types,
including file types, SHALL have type `#node`. Format mixins, custom tags, `#action`, `#argument` and `#property` SHALL
have type `#tag`. Each declaration MAY list other prototypes in `tags`. Every inheritance path SHALL end at `#root`. The
`#tag` prototype SHALL declare `tag.color` and `tag.actions`. Each custom tag SHALL supply its own color.

#### Scenario: Validate a project tag declaration

- **WHEN** a project declares `urgent` with base `[tag]` and a valid color
- **THEN** it can label a node, while the definitions of `root`, `tag` and `markdown.checkbox` require no color value
- **AND** a node carrying `urgent` uses that tag's color for its suffix without acquiring a color value of its own

#### Scenario: Reject an invalid hierarchy

- **WHEN** a project redefines a reserved tag, references an unknown base, introduces a cycle, or declares a custom tag
  without a path to `tag` or without a valid color
- **THEN** Ardent identifies the offending declaration and reason and preserves the authored YAML

### Requirement: Inherit an intrinsic name

Nodes, tags and property declarations SHALL expose `root.name` as a string. A format MAY supply the intrinsic source
name. The fallback name SHALL omit any sibling position added by the outline. A computed display name SHALL remain
independently addressable. The `#root` prototype SHALL grant `set-property root.name`. A node SHALL inherit this grant
even when its plugin supplies no writable name range.

#### Scenario: Inspect the name of a method and a declaration

- **WHEN** the reader inspects the Rust method displayed as `fn observe`
- **THEN** its name is `observe`
- **AND** inspecting the `rust.vis-item.visibility` property declaration shows its name as `visibility`

### Requirement: Inherit structural actions from the node prototype

The `#node` prototype SHALL grant `delete-node` and `move-node` on a selected source subtree. Each structural format
type SHALL inherit both grants. Deletion SHALL remove the node and its descendants as one unit. Discovery SHALL offer it
once when the owning format supports deletion on the selected node and the action is enabled there. Disabling it on a
node SHALL restrict direct deletion of that node.

#### Scenario: Inspect an inherited grant

- **WHEN** a reader inspects the actions of a Rust impl or a Markdown heading that supports deletion
- **THEN** the inspector identifies `#node` as the declaring tag for `delete-node` and shows its subtree scope without a
  project tag assignment

#### Scenario: Disable a method while its impl remains eligible

- **WHEN** the reader disables deletion on a method
- **THEN** both callers lose the offer on that method and direct submission there fails
- **AND** deleting its eligible enclosing impl still removes the method with the rest of the impl

### Requirement: Describe an argument with its own type

Each argument SHALL have type `#argument`, whose type is `#tag`. It SHALL inherit `name` and `description`, declare a
Boolean `required` flag and a `value-type`, and expose any applicable allowed values. The action SHALL own its
arguments.

#### Scenario: Inspect creation on an inline module

- **WHEN** a reader expands the arguments of `create-node` on an inline module
- **THEN** the only row is `child-type`, a required `#argument` with value type Tag
- **AND** its allowed values include the existing `#rust.fn` tag reference

## RENAMED Requirements

- FROM: `### Requirement: Inherit deletion from the root tag`
- TO: `### Requirement: Inherit structural actions from the node prototype`

## ADDED Requirements

### Requirement: Inspect structural node properties

The `#node` prototype SHALL declare `node.content` as an optional String and `node.edit-action` as the primary source
action for its instances. A format MAY supply a content value for a node or choose a more specific primary edit. The
default primary edit SHALL be the single-line `@set-property root.name` action.

#### Scenario: Inspect a structural type and a mixin

- **WHEN** a reader inspects `#rust.fn` and then its contributing mixin `#rust.vis-item`
- **THEN** their types are `#node` and `#tag`, respectively
- **AND** both expose `tag.actions` and identify the mixin as the grantor of its visibility edit

#### Scenario: Keep a type's existing content visibility setting

- **WHEN** a project overrides `show-when-empty` on `markdown.paragraph.text` and installs the bundled component that
  supplies `node.content`
- **THEN** the paragraph keeps that visibility setting and other types use the shared default
- **AND** inspecting `node.content` opens its shared declaration and edits the `content` override on `#node`

#### Scenario: Read a source text value through an existing formula or template

- **WHEN** a formula, template or view plugin reads the former short name `text` on a bundled type that now supplies
  `node.content`
- **THEN** both `text` and `content` resolve to the original source value
- **AND** an earlier component that still declares its own local `text` property keeps that declaration

#### Scenario: Inspect content on a leaf and a container

- **WHEN** a reader inspects a Markdown paragraph followed by a list
- **THEN** the paragraph shows its written text in `node.content` and the list leaves that property unset
- **AND** an action instance with type `#action` inherits `tag.actions` without inheriting the structural content or
  primary edit properties
