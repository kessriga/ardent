# Node tags

## MODIFIED Requirements

### Requirement: Type and additional tags

Every source node SHALL have one immutable type supplied by its format plugin. A child supplied solely by a project tag
SHALL have the built-in type `root`. Both kinds of node MAY carry additional custom tags. The type and additional tags
supply property and child definitions. Applying a tag SHALL preserve the receiving node’s type, path, label, kind and
fingerprint.

#### Scenario: Two checkboxes share a type

- **WHEN** a reader inspects two checkbox siblings and only the second carries `urgent` and `review`
- **THEN** each has type `markdown.checkbox` and its own checkbox state, and only the second has the two extra tags
- **AND** a stored assignment attempting to replace the type produces a diagnostic and leaves the plugin type in effect

## ADDED Requirements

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
- **THEN** the function retains its five Rust children and also shows the declared `review` child and reviewer value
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
