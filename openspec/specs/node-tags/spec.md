# node-tags Specification

## Purpose

Let each node carry its own values for properties declared by its type and additional tags, including properties
inherited from a common base.

## Requirements

### Requirement: Type and additional tags

Every source node SHALL have one immutable type supplied by its format plugin. A child supplied solely by a project tag
SHALL have the built-in type `root`. Both kinds of node MAY carry additional custom tags. The type and additional tags
supply property and child definitions. Applying a tag SHALL preserve the receiving node’s type, path, label, kind and
fingerprint.

#### Scenario: Two checkboxes share a type

- **WHEN** a reader inspects two checkbox siblings and only the second carries `urgent` and `review`
- **THEN** each has type `markdown.checkbox` and its own checkbox state, and only the second has the two extra tags
- **AND** a stored assignment attempting to replace the type produces a diagnostic and leaves the plugin type in effect

### Requirement: Built-in tag hierarchy

Every tag SHALL have a base list. The sole root, `#root`, SHALL have an empty list. Every inheritance path SHALL end
there. The predefined `#tag` SHALL extend `#root` and declare the color of a custom tag. Every custom tag SHALL descend
from `#tag` and supply its own color. Built-in and plugin type tags SHALL have no color value.

#### Scenario: Validate a project tag declaration

- **WHEN** a project declares `urgent` with base `[tag]` and a valid color
- **THEN** it can label a node, while the definitions of `root`, `tag` and `markdown.checkbox` require no color value
- **AND** a node carrying `urgent` uses that tag's color for its suffix without acquiring a color value of its own

#### Scenario: Reject an invalid hierarchy

- **WHEN** a project redefines a reserved tag, references an unknown base, introduces a cycle, or declares a custom tag
  without a path to `tag` or without a valid color
- **THEN** Ardent identifies the offending declaration and reason and preserves the authored YAML

### Requirement: Identity of an inherited property

A property SHALL retain the identity of its declaration through all direct and indirect bases. A node SHALL hold at most
one value per declaration. Separate declarations SHALL remain independently addressable even when their names and value
types match. Adding another route to a declaration SHALL preserve the existing value.

#### Scenario: Inherit and separately declare a priority

- **WHEN** `urgent` and `review` inherit `issue.priority`, and `review` also declares `review.priority`
- **THEN** applying both tags to a node with issue priority 3 gives one issue priority valued at 3 and a distinct review
  priority
- **AND** editing the review priority on that node preserves its issue priority and every other node's values

### Requirement: Describe entities and property declarations

The sole root `#root` SHALL declare an optional String property named `description`. Each entity owns its description. A
property declaration SHALL have immutable type `property`. The predefined `#property` SHALL extend `#root` and declare
`value-type` and Boolean `inline`. The latter opts a property into inline display. The inherited `show-when-empty` flag
determines whether an inline property appears beneath the node when empty. The full property viewer SHALL show empty
properties.

#### Scenario: Describe a property inherited along two paths

- **WHEN** a node inherits a described integer priority from a common base through two tags
- **THEN** its priority declaration has type `property`, value type Integer and its own visibility and description
- **AND** the node's description and priority value remain independent from that declaration

### Requirement: Permission to extend a tag

`#tag` SHALL declare the Boolean properties `allow-custom-children` and `allow-custom-properties`. Every tag definition
SHALL have an effective value for each. Each permission governs user additions of that kind to that particular
definition. A tag’s own declarations, inherited declarations, values of declared properties and contributions from
another tag SHALL remain available independently.

#### Scenario: Exercise the permissions separately

- **WHEN** a tag permits additional children and forbids additional properties
- **THEN** a user can extend it with a named child, and an attempt to extend it with a property produces a diagnostic
  naming the tag and property
- **AND** reversing the permissions allows the property addition and rejects the child addition

#### Scenario: Apply a project tag to a function

- **WHEN** a user applies `review` to a `rust.fn` node and supplies `review.reviewer` with the value `Ada`
- **THEN** the function retains its four named Rust children and also shows the declared `review` child and reviewer
  value
- **AND** adding that same child or property directly to the locked `rust.fn` definition produces a diagnostic

### Requirement: Resolve required direct children by name

A node SHALL have each direct child named by its type, additional tags or their bases. A matching named direct child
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

`#root` SHALL declare the Boolean property `show-when-empty` with a default of true. A node SHALL use its explicit
value, then its parent tag’s default for the named child, then its type’s effective default. The property SHALL govern
how the browser displays an empty node.

#### Scenario: An ordinary empty project child

- **WHEN** a project tag contributes an empty `review` child without a visibility override
- **THEN** the browser shows the child and its source preview is empty

#### Scenario: Override a type default on one node

- **WHEN** two empty nodes share a type whose visibility default is false and one node has an explicit true value
- **THEN** only the node with the explicit true value appears

### Requirement: Resolve source action permissions

A node's type, additional tags and their bases SHALL contribute action grants. A create grant names one child type. A
`set-property` grant names one property on its declaring type. Ardent SHALL offer a granted action once when the active
format plugin supports it for the target and it is enabled on that instance. An empty child SHALL support an action only
when the plugin can identify its source edit location.

#### Scenario: Two tags grant the same action

- **WHEN** an inherent impl and an additional tag on that node both grant `create-node rust.fn`
- **THEN** discovery lists a single action with the Rust plugin's name argument

#### Scenario: A grant reaches an unsupported parent

- **WHEN** a caller assigns a project tag granting `create-node rust.fn` to a trait impl or a source-free derived child
- **THEN** the node offers no such action and submitting it directly preserves the source

#### Scenario: Return child with no written type

- **WHEN** a reader looks for a return child on a function with no annotation
- **THEN** the function has no such child or child-level grant

#### Scenario: Function with no written return type

- **WHEN** a function has no return annotation and the Rust plugin can locate its insertion point
- **THEN** the function offers `set-property return-type` through the grant on `rust.fn`
- **AND** a same-named property from an unrelated tag gains no permission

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

### Requirement: Inherit an intrinsic name

Nodes, tags and property declarations SHALL expose `root.name` as a string. A format MAY supply the intrinsic source
name. The fallback name SHALL omit any sibling position added by the outline. A computed display name SHALL remain
independently addressable.

#### Scenario: Inspect the name of a method and a declaration

- **WHEN** the reader inspects the Rust method displayed as `fn observe`
- **THEN** its name is `observe`
- **AND** inspecting the `rust.fn.visibility` property declaration shows its name as `visibility`

### Requirement: Inherit deletion from the root tag

`#root` SHALL grant `delete-node` on the selected node and its descendants as one unit. Every node type SHALL inherit
that declaration. Discovery SHALL offer it once when the owning format supports deletion on the selected node and the
action is enabled there. Disabling it on a node SHALL restrict direct deletion of that node.

#### Scenario: Inspect an inherited grant

- **WHEN** a reader inspects the actions of a Rust impl or a Markdown heading that supports deletion
- **THEN** the inspector identifies `#root` as the declaring tag for `delete-node` and shows its subtree scope without a
  project tag assignment

#### Scenario: Disable a method while its impl remains eligible

- **WHEN** the reader disables deletion on a method
- **THEN** both callers lose the offer on that method and direct submission there fails
- **AND** deleting its eligible enclosing impl still removes the method with the rest of the impl
