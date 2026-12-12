## MODIFIED Requirements

### Requirement: Type and additional tags

Every source node SHALL have one immutable base supplied by its format plugin. A child supplied solely by a project tag
SHALL have the built-in base `system.node`. Both kinds of node MAY carry additional tags chosen from the resolved
catalog. The base and additional tags supply property and child definitions. Applying a tag SHALL preserve the receiving
node’s base, path, label, kind and fingerprint.

#### Scenario: Two checkboxes share a type

- **WHEN** a reader inspects two checkbox siblings and only the second carries `urgent` and `review`
- **THEN** each has base `markdown.checkbox` and its own checkbox state, and only the second has the two extra tags
- **AND** a stored assignment attempting to replace the base produces a diagnostic and leaves the plugin base in effect

#### Scenario: Assign a qualified plugin tag

- **WHEN** a reader adds an existing plugin tag to a node with another direct assignment
- **THEN** the node retains both assignments and its original base after reopening. Its source bytes and the plugin's
  declaration stay intact.

### Requirement: Built-in tag hierarchy

`#system.root` SHALL have no base. Its direct descendant is `#system.tag`, which declares `system.tag.color`,
`system.tag.actions` and `system.tag.children`. Format mixins, `#system.node`, `#system.action`, `#system.argument`,
`#system.type` and `#system.property` have base `#system.tag`. Structural format types, including file types, have base
`#system.node`. Resolution SHALL follow the base and all contributing `tags`. Every inheritance path SHALL end at
`#system.root`.

#### Scenario: Validate a project tag declaration

- **WHEN** a project declares `urgent` with the default base and a valid color
- **THEN** it can label a node, while the definitions of `system.root`, `system.tag` and `markdown.checkbox` require no
  color value
- **AND** a node carrying `urgent` uses that tag's color for its suffix without acquiring a color value of its own

#### Scenario: Reject an invalid hierarchy

- **WHEN** a project redefines a reserved tag, references an unknown base or prototype, introduces a cycle through base
  or tags, or supplies an invalid color
- **THEN** Ardent identifies the offending declaration and reason and preserves the authored YAML

### Requirement: Describe entities and property declarations

`#system.root` SHALL declare optional String `description`. Each entity owns its description. A property declaration
SHALL derive its base from its value type. `#system.property` SHALL have base `#system.tag` and declare `type` and
Boolean `inline`. The latter opts a property into inline display. The inherited `show-when-empty` flag determines
whether an inline property appears beneath the node when empty. The full property viewer SHALL show empty properties.

#### Scenario: Describe a property inherited along two paths

- **WHEN** a node inherits a described integer priority from a common base through two tags
- **THEN** its priority declaration has base `system.property`, value type Integer and its own visibility and
  description
- **AND** the node's description and priority value remain independent from that declaration

### Requirement: Resolve required direct children by name

A node SHALL have each direct child named by its base, additional tags or their bases. A matching named direct child
satisfies the requirement. Otherwise Ardent SHALL supply an empty child. Reaching a name through multiple tags or
inheritance paths SHALL create it once. Removing the last contribution SHALL remove a derived child while preserving
source children and authored data.

#### Scenario: Two tags require the same review child

- **WHEN** two assigned tags require `review` on a function whose source supplies no such child
- **THEN** the outline shows a single selectable `review` child after the source children
- **AND** removing the first tag keeps the child, and removing the second removes it from the outline
- **AND** the Rust source bytes stay identical throughout

#### Scenario: A tag requires an existing function child

- **WHEN** a project tag declares a direct child named `body` on a function
- **THEN** the existing Rust body satisfies the requirement and keeps its source preview and node path

### Requirement: Inherited visibility of empty nodes

`#system.root` SHALL declare the Boolean property `show-when-empty` with a default of true. A node SHALL use its
explicit value, then its parent tag’s default for the named child, then its base’s effective default. The property SHALL
govern how the browser displays an empty node.

#### Scenario: An ordinary empty project child

- **WHEN** a project tag contributes an empty `review` child without a visibility override
- **THEN** the browser shows the child and its source preview is empty

#### Scenario: Override a type default on one node

- **WHEN** two empty nodes share a base whose visibility default is false and one node has an explicit true value
- **THEN** only the node with the explicit true value appears

### Requirement: Resolve source action permissions

Format plugins and project tags SHALL grant specific qualified child types for creation and qualified properties for
editing. Each selector SHALL resolve those grants through the node's base and tags, retaining all grantors for each
choice. Each creation grant SHALL name one child type. Execution SHALL require permission and format support at the
target, including an insertion point for the requested child.

#### Scenario: A structural type inherits creation with no child-type grant

- **WHEN** a node inherits `@create-node` and its base and tags grant no child types
- **THEN** its properties show the inherited `@create-node` action with no child-type choices, and a request naming any
  child type fails before writing
- **AND** the host accepts only grants naming a specific child type

#### Scenario: Two tags grant the same action

- **WHEN** an inherent impl and an additional tag both grant creation of `rust.fn`
- **THEN** the effective list contains one `rust.fn` choice with both declaring tags, and choosing it on the impl
  previews a function with an outstanding `system.root.name` property

#### Scenario: A grant reaches an unsupported parent

- **WHEN** a project tag grants creation of `rust.fn` on a trait impl or a source-free derived child
- **THEN** the reader can inspect the grant, and direct submission fails with the source intact

#### Scenario: Return child with no written type

- **WHEN** a reader looks for a return child on a function with no annotation
- **THEN** the function has no such child or child-level grant

#### Scenario: Function with no written return type

- **WHEN** a function has no return annotation and the Rust plugin can locate its insertion point
- **THEN** the function offers `set-property return-type` through the grant on `rust.fn`
- **AND** a same-named property from an unrelated tag gains no permission

#### Scenario: Inspect the packaged format tags

- **WHEN** a reader inspects any Rust or Markdown tag's effective choices
- **THEN** the two selectors account for every property and child type granted by that tag or its bases
- **AND** a declared field or structural child alone confers no permission to set it or create it

### Requirement: Inherit properties from a tag-defined child

A named direct child SHALL take an applicable project property default from its parent’s base or assigned tags. Defaults
SHALL merge per property in base-first order, followed by assigned tags in assignment order. A value explicitly stored
on a child SHALL take precedence, including false, zero or an empty string. A scoped empty-node default SHALL take
precedence over the child type’s default. Project member defaults SHALL apply only to children that declare those
members.

#### Scenario: Reuse the same child under different parents

- **WHEN** a parent tag supplies a description for its named `note` child
- **THEN** matching children with no local description receive that text, including children created later
- **AND** a child belonging to an unrelated parent retains its own description

#### Scenario: Retain an explicit visibility choice

- **WHEN** a function supplies `system.root.show-when-empty: true` for `params` and one empty parameter list has an
  explicit false
- **THEN** the browser hides that list and shows the other empty parameter lists under matching functions

### Requirement: Inherit structural actions from the node prototype

The `#system.tag` prototype SHALL supply `@set-property` through `system.tag.actions`. The `#system.node` prototype
SHALL inherit it and add `@create-node`, `@move-node` and `@delete-node`. Creation SHALL require a grant for the
requested child type. Deletion SHALL remove the selected node and its descendants as one unit. Discovery SHALL offer
deletion once when enabled and supported. Disabling it on a node SHALL restrict direct deletion of that node.

#### Scenario: Compare a mixin with a structural type

- **WHEN** a reader inspects a mixin whose base is `#system.tag` and a format type whose base is `#system.node`
- **THEN** both inherit `@set-property` from `#system.tag`
- **AND** only the structural type inherits the creation, movement and deletion actions from `#system.node`

#### Scenario: Inspect an inherited grant

- **WHEN** a reader inspects the actions of a Rust impl or a Markdown heading that supports deletion
- **THEN** the inspector identifies `#system.node` as the declaring tag for `delete-node` and shows its subtree scope
  without a project tag assignment

#### Scenario: Disable a method while its impl remains eligible

- **WHEN** the reader disables deletion on a method
- **THEN** both callers lose the offer on that method and direct submission there fails
- **AND** deleting its eligible enclosing impl still removes the method with the rest of the impl

### Requirement: Inspect the properties of an action

Every action SHALL have base `system.action` or inherit it transitively. The base of `system.action`, `system.tag`,
inherits `system.root`. Common action properties SHALL include Boolean `enabled`, tag references in `granted-by` and
ordered instances in `arguments`. The sole `create-node` argument, `child-type`, SHALL require one tag reference. The
`property` selector SHALL require one qualified property declaration reference. Both selectors SHALL expose choices in
`allowed-values`.

#### Scenario: Inspect a property inherited through the action's type and tags

- **WHEN** a reader inspects `@set-property`
- **THEN** the inspector shows `system.tag.final` through `@system.action` and `#system.tag`
- **AND** it shows property declarations reached through every entry in `tags` at each level, including optional entries
- **AND** multiple paths to the same qualified declaration produce one row

#### Scenario: Inspect inherited and local grants on a Rust function

- **WHEN** the reader inspects `set-property` on a Rust function
- **THEN** its properties include its root name and base, common action properties and the property selector with its
  allowed references
- **AND** the choices identify `system.root.name` from `#system.root`, `rust.vis-item.visibility` from `#rust.vis-item`
  and `rust.fn.return-type` from `#rust.fn`

#### Scenario: Inspect a move with several eligible placements

- **WHEN** a reader opens the properties of a move action
- **THEN** the inspector shows its grant, enabled state, target node path and argument declarations
- **AND** the action picker lists the eligible direction-and-sibling pairs

#### Scenario: Inspect an action with no arguments

- **WHEN** the reader inspects the properties of `delete-node`
- **THEN** its `arguments` value is an empty list
- **AND** its description explains that deletion removes the selected node and all its descendants from the source file,
  without separate `signature` or `scope` rows

### Requirement: Describe an argument with its own type

Each argument SHALL have base `#system.argument`, whose base is `#system.tag`. It SHALL inherit `name` and
`description`, declare a Boolean `required` flag and a `type`, and expose any applicable allowed values. The action
SHALL own its arguments.

#### Scenario: Inspect creation on an inline module

- **WHEN** a reader expands the arguments of `create-node` on an inline module
- **THEN** the only row is `child-type`, a required `#system.argument` with value type Tag
- **AND** its allowed values include the existing `#rust.fn` tag reference

### Requirement: Inspect structural node properties

The `#system.node` prototype SHALL declare an optional String property `content` and an optional Range property
`source-range`. Ardent SHALL use the format’s content value when supplied and the unwrapped Source passage otherwise.
For a source-backed node, `source-range` SHALL show zero-based byte offsets with an exclusive end. The primary
`system.node.edit-action` SHALL default to the single-line `@set-property system.root.name` action. A format MAY choose
another primary edit.

#### Scenario: Inspect a structural type and a mixin

- **WHEN** a reader inspects `#rust.fn` and then its contributing mixin `#rust.vis-item`
- **THEN** their bases are `#system.node` and `#system.tag`, respectively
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
- **AND** an action instance with base `#system.action` inherits `system.tag.actions` without inheriting the structural
  content or primary edit properties

#### Scenario: Inspect a child without source syntax

- **WHEN** the reader inspects a project-only child
- **THEN** the child has no source range or source passage to supply as content

#### Scenario: Inspect the source range formula

- **WHEN** a reader inspects the declaration of `source-range`
- **THEN** the formula is `sourceRange(node)`
- **AND** it yields a Range with integer fields `start` and `end` for a source-backed node and no value for a
  project-only node

### Requirement: Resolve property and action values from their declarations

The host SHALL define property and action values only on `#system.root`, `#system.node`, `#system.action`,
`#system.property`, `#system.argument`, `#system.type` and `#system.tag`. Plugins and project configuration SHALL supply
all other domain values. The inspector SHALL follow the entity's `base` and every listed tag transitively for values
whose declarations permit value inheritance. An absent value SHALL stay unset unless a declaration or instance supplies
it.

#### Scenario: Inspect a plugin type with an unset property

- **WHEN** a plugin declares a property with the default value inheritance policy and neither the node, its base nor its
  tags supply a value
- **THEN** the inspector shows the declared property with an empty value
- **AND** if the project later supplies a value through an inherited tag, the same row shows that value

### Requirement: Choose the type of a project tag

A project tag SHALL have one base. The reader MAY choose any existing tag as its base. Omitting the base selects
`#system.tag`. A project tag MAY omit its color and list additional contributing prototypes in `tags`.

#### Scenario: Create a project hierarchy

- **WHEN** a reader creates `#bug` with base `#issue`, which declares a required `severity` with no default
- **THEN** creation requests that value, the reader can inspect it after reopening, and the base link opens `#issue`
- **AND** a different new tag may choose a structural base such as `#markdown.checkbox` or the built-in `#system.root`

### Requirement: Reserve the system tag namespace

Ardent SHALL reserve the `system` namespace and allow project tags to use the short names independently. Built-in member
IDs SHALL use their full owner ID. A project migration SHALL rewrite references to the old built-ins while preserving
unrelated text.

#### Scenario: Reuse the short name

- **WHEN** a reader defines a project tag called `node` after migrating an existing project
- **THEN** `#node` identifies that project tag and all migrated references to the built-in still identify `#system.node`

### Requirement: Rename a project tag by identity

Renaming a project tag SHALL preserve all project-owned typed references to it, its declarations and their saved values.
Ardent SHALL reject a conflicting or invalid name before changing any data.

#### Scenario: Follow a renamed tag after reopening

- **GIVEN** `#bug` has base `#issue`, a node carries `#issue` with `issue.priority = 3`, and another node has a saved
  priority hidden after detaching `#issue`
- **WHEN** the reader renames `#issue` to `#ticket` and reopens
- **THEN** the base and assignment now name `#ticket`, the priority is still 3, and reassigning `#ticket` on the second
  node reveals its saved priority
- **AND** typed Tag values follow the rename. Unrelated declarations and literal String values containing `issue` keep
  their values.

### Requirement: Confirm deletion and retire a project tag

Before deleting a project tag, Ardent SHALL show how many other places use it and ask for confirmation, including when
the count is zero. Confirmation SHALL remove the definition, unlink its uses, and retire stored values owned by its
declarations, including hidden values. Each entity that directly names the deleted tag as its base SHALL receive base
`#system.tag`. A later tag with the same name SHALL start fresh. Removing only a node assignment SHALL retain the
existing reapplication behavior.

#### Scenario: Delete a base and keep the rest of the hierarchy

- **GIVEN** the only uses of `#issue` are one node assignment and the base of `#bug`, and `#defect` has base `#bug`
- **WHEN** the reader requests deletion of `#issue`
- **THEN** the prompt reports two places, and cancellation preserves both
- **WHEN** the reader confirms that deletion
- **THEN** the assignment disappears, `#bug.base` becomes `#system.tag`, and `#defect.base` remains `#bug` after
  reopening

#### Scenario: Reuse the name after deletion

- **GIVEN** a node previously stored `issue.priority = 3` and later detached the tag, and another declaration owns a
  distinct priority
- **WHEN** the reader confirms deletion, recreates `#issue` with an integer priority and assigns it to the node
- **THEN** the old 3 does not return and the other declaration's value survives
- **AND** sync and reopening preserve this result

## ADDED Requirements

### Requirement: Derive property bases from type entities

Each built-in and enabled plugin value type SHALL have a catalog entity with base `#system.type`. That prototype SHALL
inherit from `#system.tag`. Its `property-base` link SHALL default to `#system.property`. Each property SHALL derive its
immediate base from the type entity and retain its defining owner and independent tags.

#### Scenario: Change the type of a declaration

- **WHEN** a reader changes an empty project DateTime property to String and reopens it
- **THEN** its base is `#system.property`, its qualified name is unchanged and date-specific defaults disappear
- **AND** the declaration retains its unrelated settings

#### Scenario: Edit a standalone property in the tag catalog

- **GIVEN** a project property has `base: system.property`, the tag `marked` and
  `system.property.type: datetime.DateTime`
- **THEN** the Inspector shows `base: #datetime.date-property` and `type: #datetime.DateTime`
- **WHEN** the reader changes the type to String, saves and reopens the catalog
- **THEN** the property has base `#system.property` and retains `marked` and its local settings

#### Scenario: Invalid inheritance

- **WHEN** a declaration would introduce a cycle or name an unknown base
- **THEN** Ardent rejects the edit and preserves saved data
