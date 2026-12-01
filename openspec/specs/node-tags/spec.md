# node-tags Specification

## Purpose

Let each node carry its own values for properties declared by its type and additional tags, including properties
inherited from a common base.

## Requirements

### Requirement: Type and additional tags

Every node SHALL have one immutable `type` supplied by its format plugin and MAY have a `tags` property containing a set
of additional custom tags. Both supply property definitions. Applying a tag SHALL preserve the node path, label, kind
and fingerprint.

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
`value-type` and Boolean `visible`. Visibility controls inline display.

#### Scenario: Describe a property inherited along two paths

- **WHEN** a node inherits a described integer priority from a common base through two tags
- **THEN** its priority declaration has type `property`, value type Integer and its own visibility and description
- **AND** the node's description and priority value remain independent from that declaration
