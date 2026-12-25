# node-tags Specification

## Purpose

Let each node carry its own values for properties declared by its type and additional tags, including properties
inherited from a common base.

## Requirements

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

`#system.root` SHALL have no base and declare `commands` as a command reference list. `#system.tag` has base
`#system.root` and declares `color`, `actions`, `children`, `requires` and `invariants`. Format mixins, `#system.node`,
`#system.action`, `#system.command`, `#system.argument`, `#system.type`, `#system.rule` and `#system.property` have base
`#system.tag`. Structural types, including files, have base `#system.node`. Ardent SHALL follow every `base` and `tags`
path to `#system.root`.

#### Scenario: Validate a project tag declaration

- **WHEN** a project declares `urgent` with the default base and a valid color
- **THEN** it can label a node, while the definitions of `system.root`, `system.tag` and `markdown.checkbox` require no
  color value
- **AND** a node carrying `urgent` uses that tag's color for its suffix without acquiring a color value of its own

#### Scenario: Reject an invalid hierarchy

- **WHEN** a project redefines a reserved tag, references an unknown base or prototype, introduces a cycle through base
  or tags, or supplies an invalid color
- **THEN** Ardent identifies the offending declaration and reason and preserves the authored YAML

### Requirement: Identity of an inherited property

A property SHALL retain the identity of its declaration through all direct and indirect bases. A node SHALL hold at most
one instance value per declaration. Values supplied by separate stored view entries SHALL retain their entry identities,
even when they share a declaration. Separate declarations SHALL remain independently addressable even when their names
and value types match. Adding another route to a declaration SHALL preserve the existing value.

#### Scenario: Inherit and separately declare a priority

- **WHEN** `urgent` and `review` inherit `issue.priority`, and `review` also declares `review.priority`
- **THEN** applying both tags to a node with issue priority 3 gives one issue priority valued at 3 and a distinct review
  priority
- **AND** editing the review priority on that node preserves its issue priority and every other node's values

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

### Requirement: Permission to extend a tag

`#system.tag` SHALL declare a Boolean `final`. A final tag SHALL reject additional property and child declarations.
Setting the values of its declared properties SHALL remain possible. A tag referenced through its `tags` property SHALL
retain ownership of the declarations it contributes.

#### Scenario: Exercise the permissions separately

- **WHEN** an earlier project permits one kind of extension and forbids the other
- **THEN** its effective `final` value is true and attempts to add either kind of declaration fail

#### Scenario: Apply a project tag to a function

- **WHEN** a user applies `review` to a `rust.fn` node and supplies `review.reviewer` with the value `Ada`
- **THEN** the function retains its four named Rust children and also shows the declared `review` child and reviewer
  value
- **AND** adding that same child or property directly to the locked `rust.fn` definition produces a diagnostic

#### Scenario: Set tags on a final Rust field definition

- **WHEN** a project sets `tags` on final `rust.field` to require `review`
- **THEN** new fields receive the requirements of `review`, and the tag reference appears under `tags`
- **AND** an attempt to declare a new property directly on `rust.field` fails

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

### Requirement: Inherit an intrinsic name

Nodes, tags and property declarations SHALL expose `system.root.name` as a string. A format MAY supply the intrinsic
source name. The fallback name SHALL omit any sibling position added by the outline. A computed display name SHALL
remain independently addressable. The `#system.root` prototype SHALL grant `set-property system.root.name`. A node SHALL
inherit this grant even when its plugin supplies no writable name range.

#### Scenario: Inspect the name of a method and a declaration

- **WHEN** the reader inspects the Rust method displayed as `fn observe`
- **THEN** its name is `observe`
- **AND** inspecting the `rust.vis-item.visibility` property declaration shows its name as `visibility`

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

### Requirement: Resolve stored inputs on the proposed outline

Creation SHALL require the child type and the format inputs needed to build the node. Ardent SHALL evaluate domain
property requirements on the resulting nodes and report missing values as diagnostics.

#### Scenario: Inherit a required name

- **WHEN** a node inherits `system.root.name`
- **THEN** it inherits the requirement for a name
- **AND** a named Rust function still requires a written identifier, while the format supplies a tuple field's name

#### Scenario: Require a tag in a particular context

- **WHEN** one declaration requires an applied tag whose property lacks a required value
- **THEN** Ardent applies the tag and reports the missing property on the instance

### Requirement: Restrict an argument or property to typed values

A property or argument declaration SHALL support an optional `allowed-values` rule evaluated in its instance context.
Each entry SHALL be a value of the declared type. A reference SHALL identify its existing target. An omitted or empty
fixed list SHALL impose no membership restriction. Type, target-tag and action eligibility rules SHALL still apply. When
a selector computes zero eligible targets, it SHALL offer no selection.

#### Scenario: Describe the value of a selected property

- **WHEN** the action has a concrete property choice with a description
- **THEN** the `@set-property` value argument uses the description of that property's effective declaration
- **AND** the generic action and properties without descriptions use a description of the value argument itself

#### Scenario: A tag reference is the selected value

- **WHEN** a braced struct and a tuple struct both permit field creation
- **THEN** their child-type selectors both accept the same reference to `#rust.field`
- **AND** selecting it supplies exactly one tag value. Preview determines which properties of the prospective field need
  input.

#### Scenario: A literal retains its type

- **WHEN** a String property has allowed values `todo` and `done`
- **THEN** selecting `done` yields the string and submitting a string outside the set fails validation

#### Scenario: An empty fixed list retains independent constraints

- **WHEN** a String property with a saved value of `done` loses its last fixed choice
- **THEN** the existing value remains valid and the reader may enter `paused`
- **WHEN** a Reference property has empty fixed choices and no available target carrying its required tag
- **THEN** its picker has no eligible targets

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
`#system.command`, `#system.property`, `#system.argument`, `#system.type`, `#system.rule` and `#system.tag`. Plugins and
project configuration SHALL supply all other domain values. For inheritable values, the Inspector SHALL follow `base`
and all `tags` transitively. A value SHALL stay unset unless a declaration or instance supplies it.

#### Scenario: Inspect a plugin type with an unset property

- **WHEN** a plugin declares a property with the default value inheritance policy and neither the node, its base nor its
  tags supply a value
- **THEN** the inspector shows the declared property with an empty value
- **AND** if the project later supplies a value through an inherited tag, the same row shows that value

### Requirement: Identify plugin tags by namespace

Every tag declared by a plugin SHALL have the ID `<namespace>.<local-name>`. The namespace MAY differ from the package
name. Plugins MAY share a namespace when they declare different tag IDs. Ardent SHALL detect a duplicate qualified ID
and identify the conflicting declarations. A plugin that omits its namespace SHALL use its package name. A property's
identity SHALL include its declaring tag's full ID.

#### Scenario: Two packages supply tags for the same language

- **WHEN** the `markdown` format plugin supplies `markdown.checkbox` and the `markdown-task` view plugin supplies
  `markdown.task`
- **THEN** a reader can inspect both declarations and identify `markdown.task.deadline` as a member of the mixin

#### Scenario: Two plugins declare the same tag

- **WHEN** two enabled plugins declare the local tag `task` in the namespace `markdown`
- **THEN** Ardent reports the conflicting `markdown.task` declaration and identifies both plugins

### Requirement: Define a fixed intrinsic default for every value type

Each built-in and plugin value type SHALL define one intrinsic default. It SHALL be a fixed value or absence. Readers
SHALL NOT be able to change it. Configuring a type on one declaration SHALL preserve its intrinsic default.

#### Scenario: Request built-in defaults

- **WHEN** a caller requests the intrinsic defaults of Boolean, Integer, Number, String, List and Range
- **THEN** it receives `false`, `0`, `0`, `""`, `[]` and `0..0` respectively
- **AND** every List has the same empty default regardless of item type or fixed choices

#### Scenario: Request a default with no value

- **WHEN** a caller requests the intrinsic default of Reference, Tag, Type, Node, NodePath, Property, Action, Argument,
  Command, Formula, Operation, Color, Value or Dyn
- **THEN** the result is absence, with no selected target, expression or operation

### Requirement: Select and validate a property default on request

When a caller requests a default, Ardent SHALL choose the property's explicit default if present and otherwise the
type's intrinsic default. It SHALL check the result against the current declaration and context. It SHALL report an
invalid result without substituting another value. Absence SHALL fail a requirement. Ordinary lookup SHALL keep missing
optional properties unset and preserve existing values.

#### Scenario: Keep a default local to its declaration

- **GIVEN** `issue.priority` and `issue.score` are Integers and only `priority` declares a default of 5
- **WHEN** a caller requests both defaults
- **THEN** the results are 5 and 0 respectively
- **WHEN** the default changes to 7
- **THEN** the next request returns 7 and nodes that already hold 5 or 0 keep their values

#### Scenario: Assign a tag without filling optional properties

- **WHEN** a reader assigns a tag with an optional priority default of 5 to a node with no priority
- **THEN** the property viewer shows an unset priority and the view entry has no priority field
- **AND** local, inherited, named child and derived values on other nodes still take precedence over the default

#### Scenario: Check an intrinsic value only when requested

- **WHEN** a reader declares an Integer with minimum 1 and no explicit default
- **THEN** the declaration succeeds
- **WHEN** a caller requests a default for that property
- **THEN** Ardent reports that zero falls outside the range and leaves the property unchanged

#### Scenario: Require a target or a date

- **WHEN** a caller requests a default for a required Reference or `datetime.DateTime` without an explicit default
- **THEN** Ardent identifies the missing required value and supplies neither a target nor a date

### Requirement: Control value inheritance on a property declaration

The viewer and action eligibility SHALL use the same effective value for the same property and receiver. Ardent SHALL
resolve the declaration and its constraints independently of the formula. Without a formula, lookup SHALL ignore
ancestor values and retain local values and applicable defaults. Changing a formula SHALL preserve local values and
explicit absences on every receiver.

#### Scenario: Edit or unset an inherited value

- **GIVEN** a property uses `replace(this)`
- **WHEN** a reader edits an inherited list
- **THEN** the editor starts with the effective list and saves the edited list on the entity
- **WHEN** the reader unsets an inherited optional property
- **THEN** the entity records local absence and the provider keeps its value

#### Scenario: Disable inheritance for linked entities

- **WHEN** the reader clears a formula that supplies an optional inherited value
- **THEN** a receiver with no local value shows the property unset
- **AND** Ardent creates no local values or absence markers on the receivers

#### Scenario: Review an inheritance change across formats

- **GIVEN** `#system.node` applies a project tag that supplies an optional property, and Markdown and Rust are enabled
- **WHEN** a reader clears the property's formula and restores it
- **THEN** inheritors in both formats resume following their providers and existing local overrides survive

#### Scenario: An open function has a final type

- **WHEN** a reader inspects a fresh function `parse` with final type `rust.fn`
- **THEN** the function shows `system.tag.final` as false and accepts its own declaration of `review-note`
- **AND** inspecting `rust.fn` shows true and adding a declaration directly to it fails
- **AND** applying an additional final tag to the function also leaves its own final value false

#### Scenario: A final owner edits an existing value

- **WHEN** the owner has `final: true` and the reader edits an existing writable property, including appending a tag to
  its `tags` list
- **THEN** the edit succeeds subject to that property's usual constraints
- **AND** properties contributed by the added tag keep their declaring owner

#### Scenario: Descriptions, named child defaults and actions

- **WHEN** a type has its own `system.root.description` and grants actions through several tags
- **THEN** a fresh node has an empty description and inherits the action grants under the existing combination rules
- **AND** an explicit description default for this named child still supplies the child's description
- **AND** a description authored on the child takes precedence over that default

#### Scenario: Inspect or change the inheritance setting

- **WHEN** the reader inspects the declarations of `system.tag.final`, `system.root.description` and
  `system.tag.actions`
- **THEN** the first two have no formula and the third inherits `replace(this)`
- **WHEN** a project clears a property's formula and a prototype supplies a value for it
- **THEN** the instance can inspect the declaration and supply its own value without receiving the prototype's value

#### Scenario: Assign a project property on a tag

- **GIVEN** `review` declares integer `priority` and string `note` with a cleared formula on `note`
- **AND** `review.fields` supplies both values and the derived tag `urgent` supplies its own `review.priority`
- **WHEN** a node is tagged `urgent`
- **THEN** the node sees the priority from `urgent` and can supply its own priority or note
- **AND** the note authored on `review` is visible in that tag's own viewer and stays unset on the fresh node
- **WHEN** the reader edits the priority on a final project tag and later clears that override
- **THEN** the viewer saves each edit and the priority stays unset after reopening and after a prototype edit

#### Scenario: Detach on first list edit

- **GIVEN** B and C both inherit A's list and A appends an item
- **THEN** both display the updated list
- **WHEN** B appends its own item and A later removes a different item
- **THEN** B retains its edited copy, C follows A, and each value still belongs to the same declaration

#### Scenario: Toggle inheritance and reopen

- **GIVEN** B inherits A's integer, C owns an integer and D owns an empty value
- **WHEN** a reader clears the formula, creates E, restores the formula and reopens
- **THEN** B and E inherit A's current integer, C keeps its own integer and D remains unset

### Requirement: Keep a concrete node's declarations distinct

A concrete node SHALL be able to own a named, typed declaration. Adding it SHALL affect only that node. Declaration
identity SHALL include the owner. Same-name declarations from different owners SHALL have independently addressable
values. Reusing the name on the same owner SHALL fail.

#### Scenario: A tag and a function each declare priority

- **WHEN** `parse` already inherits `review.priority` and the reader declares a local integer `priority`
- **THEN** the property viewer shows two rows in their respective groups
- **AND** saving 3 on the local row and 1 on the tag row restores the two distinct values after reopening
- **AND** trying to add another local `priority` reports a duplicate and preserves both values

### Requirement: Preserve values when assigned tags change

A reader SHALL be able to add, change and remove directly assigned tags through the node's writable list. Removing the
last path to a declaration SHALL hide its row and preserve any saved value under its declaring owner's qualified key.
Reapplying the tag SHALL reveal the existing value once.

#### Scenario: Remove and reapply a tag twice

- **GIVEN** a node has `review.reviewer = Ada` and its own distinct property also named `reviewer`
- **WHEN** the reader removes the only assignment providing `review.reviewer`
- **THEN** the review row disappears and the node's own reviewer stays visible
- **WHEN** the reader reapplies and removes the tag, then reopens and reapplies it again
- **THEN** the review group shows a single reviewer with value `Ada`
- **WHEN** another assigned tag or the type still supplies that same declaration after removal
- **THEN** its saved value stays visible throughout

### Requirement: Update fixed choices by declaration identity

Renaming a choice SHALL update its position in the declaration and every saved use belonging to that declaration,
including tag fields, named child defaults and node values hidden after tag removal. Removing an in-use choice SHALL
change its uses only upon confirmed replacement. The host SHALL validate the final typed choices and all replacements
before publication.

#### Scenario: Rename a choice while a tag is detached

- **GIVEN** a tag value, a named child default and a hidden node value all use `review.state = done`
- **WHEN** the reader renames the option to `closed` and reapplies the tag to the node
- **THEN** all three uses show `closed` after reopening, and inherited readers see the updated value
- **AND** a separate declaration's `done` and ordinary text containing `done` retain their values

#### Scenario: Restrict a previously unrestricted declaration

- **WHEN** a reader appends the first choice to a previously unrestricted declaration
- **THEN** the replacement check includes distinct saved values and their hidden uses
- **AND** saving a nonempty restriction that excludes a saved value requires an eligible replacement or cancellation

#### Scenario: Repair equivalent Number choices

- **GIVEN** a Number declaration contains both `1` and `1.0`
- **WHEN** the reader removes one of those choices
- **THEN** existing uses retain their saved values and the remaining equivalent choice stays available
- **AND** adding a new choice equivalent to the remaining one is rejected

### Requirement: Declare a list of typed project values

A project or node-local declaration SHALL accept lists of String, Boolean, Integer, Number, Tag and Reference items.
Editing SHALL preserve item type, order and duplicates. Fixed choices SHALL restrict each item. A required list SHALL
contain at least one item. Tag and Reference items SHALL meet their declared eligibility rules.

#### Scenario: Replace an option that occurs twice in one list

- **GIVEN** a list contains `done`, `todo` and `done` in that order
- **WHEN** the reader removes the allowed choice `done` and confirms replacement with `closed`
- **THEN** the preview counts both occurrences and reopening shows `closed`, `todo`, `closed`

#### Scenario: Keep Reference identity and literal String items

- **WHEN** a node referenced from a list moves and sync reconciles it
- **THEN** each Reference item follows the node, including items in tag fields and named child defaults
- **AND** a String item containing identical marker text retains its literal characters

### Requirement: Configure integer ranges on the value type

A value type SHALL describe its editable settings, expose their current values and validate changes to them. Integer
SHALL offer optional inclusive integer settings named `min` and `max`. The same settings SHALL apply to each item of a
List of Integer. The host SHALL apply bounds alongside fixed choices on creation and editing.

#### Scenario: Inclusive bounds apply independently

- **GIVEN** Integer has min 1 and max 5
- **THEN** 1 and 5 are valid and 0 and 6 are invalid
- **WHEN** a reader clears min
- **THEN** 0 becomes valid and 6 remains invalid

#### Scenario: Tightening a bound preserves existing uses

- **WHEN** a reader sets a bound that excludes a fixed choice, a tag field, a child default or a saved node value,
  including an item on a detached or orphaned entry
- **THEN** the host reports the conflict and preserves the declaration and its values
- **WHEN** min exceeds max
- **THEN** the host rejects the edit

### Requirement: Choose the type of a project tag

A project tag SHALL have one base. The reader MAY choose any existing tag as its base. Omitting the base selects
`#system.tag`. A project tag MAY omit its color and list additional contributing prototypes in `tags`.

#### Scenario: Create a project hierarchy

- **WHEN** a reader creates `#bug` with base `#issue`, which declares a required `severity` with no default
- **THEN** creation completes without requesting severity and the base link opens `#issue` after reopening
- **AND** a node that inherits the requirement without a value shows the missing severity in the error outline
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

### Requirement: Inherit command references independently of action grants

Command entities SHALL inherit from `#system.command`. Ardent SHALL resolve `⁘system.root.commands` using `union(this)`
across the target's base and tags, including transitive contributions. It SHALL offer each eligible command once per
qualified ID. A reference SHALL convey no permission to execute an action. Only Ardent and plugins SHALL supply
executable commands.

#### Scenario: Inherit the same command twice

- **WHEN** a target inherits the same command through its base and an independent tag
- **THEN** the eligible command appears once
- **AND** disabling its required action prevents invocation even while the reference remains

#### Scenario: Distinguish a command from an action

- **WHEN** a reader inspects `>rust.rename` and `@rust.rename`
- **THEN** the command inherits from `#system.command` and the action inherits from `#system.action`
- **AND** a command reference cannot substitute for an action grant

### Requirement: Separate formulas from action calls

A `formula` SHALL have type `Formula` and evaluate pure CEL to a value or absence. An action's `call` SHALL have type
`Operation` and describe a single registered effectful function call with arguments. Only execution of an authorized
action SHALL invoke that call. The function MAY return no value.

#### Scenario: Inspect and execute an action

- **WHEN** a reader inspects an action, requests a preview and cancels it
- **THEN** the reader can see its call and no effectful function runs
- **WHEN** a permitted action with a void result runs successfully
- **THEN** the caller receives a successful outcome without a fabricated value

#### Scenario: Reject effects in a formula and multiple calls in an operation

- **WHEN** a declaration invokes an effectful function from a formula or specifies two effectful calls in one operation
- **THEN** Ardent reports the invalid declaration and invokes neither effect

### Requirement: Authorize receipt of an existing subtree

A change of parent SHALL require an enabled source move grant and a destination declaration accepting the source type.
Ardent SHALL resolve both through the base and tags, including transitive contributions and instance restrictions. A
create grant alone SHALL confer no receipt permission. Sibling placement SHALL require no receipt grant.

#### Scenario: Destination grants only creation

- **GIVEN** a tracked file root grants creation of `rust.fn` but does not permit receipt of that type
- **WHEN** a reader searches for a destination or an agent submits that root directly
- **THEN** the picker omits the root and the direct request names the denied destination without writing

#### Scenario: Inspect and revoke inherited receipt

- **WHEN** the parent inherits receipt of the selected type through a tag’s base
- **THEN** the inspector identifies the contributing owner and discovery includes the eligible parent
- **AND** removing the only grant before approval invalidates the move

#### Scenario: Disable the structural grant on a semantic target

- **WHEN** a Rust declaration offers the Move command but its source move permission is disabled
- **THEN** neither the command reference nor a direct semantic action request permits relocation

### Requirement: Resolve intrinsic property values and formulas

Ardent SHALL expose the receiver's local contribution through `⁘system.property.value` and the effective expression
through `⁘system.property.formula`. Both reads SHALL be intrinsic. Formula lookup SHALL use fixed replacement through
the property's prototypes, starting from the base selected by its value type. `#system.property` SHALL supply
`replace(this)`. A local expression or explicit absence SHALL override the inherited formula.

#### Scenario: Resolve a formula without evaluating it

- **WHEN** a reader inspects an ordinary Integer declaration with no formula override
- **THEN** its formula is `replace(this)` and reading the formula does not invoke it
- **WHEN** the reader explicitly clears the formula
- **THEN** it stays absent through prototype changes until the reader restores it

#### Scenario: Follow a property's type

- **WHEN** a property derives its base from a type whose property prototype supplies a custom formula
- **THEN** the property inherits that expression unless it has an override
- **AND** changing the receiver's local value leaves the formula unchanged

### Requirement: Resolve replacement from local ownership

`replace(this)` SHALL use the existing prototype order through the base and assigned tags, with each ancestor visited
once before its descendants. The last contribution wins, with the receiver's own contribution last. Explicit absence
SHALL mask earlier values. A missing contribution SHALL leave the preceding result intact. A list SHALL replace the
whole preceding list, retaining order and duplicates.

#### Scenario: Distinguish an empty list from a clear

- **GIVEN** two tags supply different lists and the later tag supplies `[b, b]`
- **WHEN** a receiver with both tags has no local contribution
- **THEN** the effective list is `[b, b]`
- **WHEN** the receiver stores `[]`
- **THEN** its effective value is an empty list
- **WHEN** the reader clears the optional property and the later tag changes
- **THEN** the property stays unset

### Requirement: Combine typed list contributions

`union(this)` SHALL combine local contributions from each distinct ancestor in prototype order and then the receiver. It
SHALL retain the first occurrence of each item by typed identity and preserve every contributor's local list. An absent
contribution SHALL add no items and SHALL NOT mask another list. Ardent SHALL reject a union on a scalar and identify
the declaration.

#### Scenario: Reach a shared ancestor and independent contributors

- **GIVEN** a shared ancestor stores `[a, b]`, a derived base adds `[c]` and an assigned tag inheriting the same
  ancestor adds `[b, d]`
- **WHEN** a receiver adds `[d, e, e]`
- **THEN** the effective list is `[a, b, c, d, e]` and the receiver still stores `[d, e, e]`
- **WHEN** the receiver removes its local `d`
- **THEN** the inherited `d` remains visible until its last provider removes it

#### Scenario: Apply item identity

- **WHEN** a Number list combines `[1, 2]` and `[1.0, 3]`
- **THEN** the result contains one item for 1, followed by 2 and 3

#### Scenario: Distinguish no contribution from an empty list

- **WHEN** neither a receiver nor its ancestors supplies a list
- **THEN** the union is absent
- **WHEN** one supplies an empty list
- **THEN** the result is a present empty list

#### Scenario: Reject a scalar union

- **WHEN** a reader tries to save `union(this)` on the Integer declaration `review.priority`
- **THEN** Ardent identifies `review.priority`, explains that union requires a list and preserves the previous
  declaration

### Requirement: Declare property requirements on a tag

`#system.tag` SHALL declare `⁘system.tag.requires` as a list of Property references with the read-only formula
`union(this)`. Each contributor SHALL name only local or inherited properties available on that tag by qualified name.
Resolution SHALL retain every declaring tag for each distinct property through `base` and `tags`. Property declarations
SHALL no longer expose `⁘system.property.required`.

#### Scenario: Require an inherited date in one context

- **GIVEN** `#task.task` declares `⁘task.task.due` and `#task.recurring` derives from it and requires that date
- **WHEN** a reader compares nodes carrying each tag
- **THEN** only the recurring task needs a date and both use the same declaration
- **AND** an unrelated property also named `due` cannot satisfy the requirement

#### Scenario: Retain every contributor

- **GIVEN** a base and another tag both require the same property and two paths lead to that base
- **WHEN** a descendant removes its own requirement
- **THEN** the effective list still contains the property once and identifies both remaining contributors
- **WHEN** a reader tries to clear, replace or override the formula on `requires`
- **THEN** Ardent rejects the change and keeps the union

#### Scenario: Reject an unavailable reference

- **WHEN** a tag names a missing property or loses the last path to a property it still requires
- **THEN** the diagnostic names the tag and qualified property and Ardent preserves the prior declarations

#### Scenario: Combine provider and project requirements

- **WHEN** a project extends `#rust.field` with a required local review property
- **THEN** the format still asks for the field name and declared type. Ardent reports a missing review value after
  creation
- **AND** action arguments, tag applications and composite fields retain their own required flags

### Requirement: Preserve values as requirements change

Adding a requirement SHALL preserve existing values and ownership. Readers SHALL be able to clear required values and
restore inheritance.

#### Scenario: Restore a required value

- **WHEN** restoring an override would reveal a valid inherited priority of zero
- **THEN** the restore succeeds and the priority follows its provider
- **WHEN** restoring a different required property would leave it absent
- **THEN** Ardent restores inheritance and reports the missing value

#### Scenario: Lift the last requirement

- **WHEN** a node keeps the task tag and loses the last requirement for its due date
- **THEN** the date and its ownership survive sync and reopen

### Requirement: Declare rules as entities

Each rule SHALL have base `#system.rule`, inherit `name` and `description` and require `⁘system.rule.formula` of type
Formula and `⁘system.rule.message` of type String. The declaring owner and local name SHALL identify a rule. For a
precondition the owner includes the action on which the rule is declared. The intrinsic defaults SHALL be absence for
`Rule` and an empty list for `List<Rule>`.

#### Scenario: Inspect two rules with the same name

- **WHEN** two tags each contribute an invariant named `progress`
- **THEN** the Inspector lists two rules with their respective owners, formulas and messages
- **AND** a duplicate name on the same owner fails without replacing the first rule

### Requirement: Retain every inherited rule

`⁘system.tag.invariants` and `⁘system.action.preconditions` SHALL each have type `List<Rule>` and the fixed, read-only
formula `union(this)`. Ardent SHALL combine contributions through `base` and every entry in `tags` in prototype order.
Each distinct rule SHALL apply once. Every applicable precondition SHALL pass before its action can run. Each failed
invariant SHALL produce a diagnostic on its receiver.

#### Scenario: Reach a shared ancestor twice

- **GIVEN** a base and an assigned tag both inherit the same invariant and the same action precondition
- **WHEN** the reader removes both local contributions on the descendant
- **THEN** the ancestor's rules still appear once each and still apply
- **AND** replacing, clearing or overriding either list formula fails

#### Scenario: Strengthen an inherited action

- **GIVEN** `#task.task` grants `@task.markDone` with a precondition and `#task.recurring` derives from it
- **WHEN** `#task.recurring` adds a period check to that action and another assigned tag also grants it
- **THEN** one action retains its identity, arguments, call and grantors, and requires both checks
- **AND** a one-off task retains only the original check

### Requirement: Validate the complete result of an edit

Ardent SHALL report failed invariants on each affected receiver after saving an authorized edit.

#### Scenario: Change a shared frequency

- **GIVEN** an active task has completed two of three repetitions and inherits its frequency
- **WHEN** a reader lowers the provider's frequency to two
- **THEN** the change persists and the active task reports its invariant failure

#### Scenario: Change several fields in one action

- **WHEN** one granted action sets the count to three and marks the task complete
- **THEN** Ardent saves both fields together and evaluates the invariant on the completed task

#### Scenario: Create or assign with required inputs

- **WHEN** the reader completes a draft with individually valid values that together violate a rule
- **THEN** Ardent saves the contributions and reports the failed invariant on the resulting entity

#### Scenario: Change a descendant read by a rule

- **WHEN** moving a child would violate a rule on the former parent or an ancestor of the destination
- **THEN** Ardent moves the child and reports the failure on each affected ancestor

### Requirement: Reserve the local property owner

Ardent SHALL reserve the tag ID `self` for the current node. A local declaration and a property inherited from a tag
with the same member name SHALL remain distinct.

#### Scenario: Reject a conflicting owner

- **WHEN** a reader loads or creates a tag named `self`
- **THEN** Ardent rejects the reserved name before writing any project data

#### Scenario: Resolve a local declaration on the current node

- **GIVEN** a node declares `priority` and inherits `review.priority`
- **WHEN** a property formula or rule evaluates `property(self.priority)` or `property('self.priority')`
- **THEN** both lookups identify the node's declaration and `property(review.priority)` identifies the inherited one
- **AND** a missing local declaration fails only when the lookup runs on that node

#### Scenario: Keep view entry IDs private

- **GIVEN** the view entry `4k2m9qx7tb` declares `priority` on the current node
- **WHEN** a rule calls `property()` with the literal or computed string `self:4k2m9qx7tb.priority`
- **THEN** the lookup reports an unknown declaration

### Requirement: Bind edit arguments to the property being edited

An edit precondition SHALL receive the selected or proposed property as a native declaration. The receiver SHALL show
its values before the edit.

#### Scenario: Add a property

- **WHEN** a reader proposes an `estimate` property on a node or tag
- **THEN** `arguments.property.name` is `estimate` even though the declaration has no stored value yet
- **AND** a failed precondition leaves the declaration absent

#### Scenario: Repair a local formula

- **WHEN** a reader changes the formula of the node's own Integer property `priority`
- **THEN** `arguments.property` equals `property(self.priority)` and `arguments.value` holds the formula text

### Requirement: Validate a property rename against the proposed project

Ardent SHALL keep CEL text unchanged when renaming a project or node-local property. It SHALL apply the usual edit
checks to the proposed project. It SHALL NOT reject a rename based on a prediction of which keys a rule might use.

#### Scenario: An invariant fails on a proposed rename

- **GIVEN** a rule requires a property key to be present
- **WHEN** a rename removes the key and the invariant fails on the proposed receiver
- **THEN** Ardent saves the rename and reports the failure on the affected receiver

#### Scenario: A rule reaches a lookup later

- **GIVEN** a precondition calls `property('task.count')` in a branch the rename never invokes
- **WHEN** a reader renames `task.count` to `task.total` and validation succeeds
- **THEN** Ardent saves the declaration and its values under the new name and keeps the precondition unchanged
- **WHEN** a later action reaches the old lookup
- **THEN** Ardent reports the missing declaration and refuses that action

#### Scenario: A collection carries an unrelated property

- **WHEN** a rule compares a tag from a map that also contains a Boolean or reads a key selected at runtime
- **THEN** the rename succeeds if the proposed project passes validation
