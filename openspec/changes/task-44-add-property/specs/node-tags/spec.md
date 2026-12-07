## MODIFIED Requirements

### Requirement: Resolve property and action values from their declarations

The host SHALL define property and action values only on `#root`, `#node`, `#action`, `#property` and `#tag`. Format
plugins and users SHALL supply all other domain values. The inspector SHALL follow the entity's `type` and every listed
tag transitively for values whose declarations permit value inheritance. An absent value SHALL stay unset unless a
declaration or instance supplies it.

#### Scenario: Inspect a plugin type with an unset property

- **WHEN** a plugin declares a property with the default value inheritance policy and neither the node, its type nor its
  tags supply a value
- **THEN** the inspector shows the declared property with an empty value
- **AND** if the project later supplies a value through an inherited tag, the same row shows that value

## ADDED Requirements

### Requirement: Control value inheritance on a property declaration

`#property` SHALL declare Boolean `inherit-value`, defaulting to true. A false value SHALL exclude prototype values from
lookup through both type and tags. The declaration, its type and constraints SHALL remain available. An entity's own
value, an explicit default addressed to it, and the property's own default SHALL remain eligible. The viewer and action
eligibility SHALL use the same resolved value.

#### Scenario: An open function has a final type

- **WHEN** a reader inspects a fresh function `parse` with final type `rust.fn`
- **THEN** the function shows `tag.final` as false and accepts its own declaration of `review-note`
- **AND** inspecting `rust.fn` shows true and adding a declaration directly to it fails
- **AND** applying an additional final tag to the function also leaves its own final value false

#### Scenario: A final owner edits an existing value

- **WHEN** the owner has `final: true` and the reader edits an existing writable property, including appending a tag to
  its `tags` list
- **THEN** the edit succeeds subject to that property's usual constraints
- **AND** properties contributed by the added tag keep their declaring owner

#### Scenario: Descriptions, named child defaults and actions

- **WHEN** a type has its own `root.description` and grants actions through several tags
- **THEN** a fresh node has an empty description and inherits the action grants under the existing combination rules
- **AND** an explicit description default for this named child still supplies the child's description
- **AND** a description authored on the child takes precedence over that default

#### Scenario: Inspect or change the inheritance setting

- **WHEN** the reader inspects the declarations of `tag.final`, `root.description` and `tag.actions`
- **THEN** their `property.inherit-value` values are false, false and true respectively
- **WHEN** a project declares a property with `inherit-value: false` and a prototype supplies a value for it
- **THEN** the instance can inspect the declaration and supply its own value without receiving the prototype's value

#### Scenario: Assign a project property on a tag

- **GIVEN** `review` declares integer `priority` and string `note` with `inherit-value: false`
- **AND** `review.fields` supplies both values and the derived tag `urgent` supplies its own `review.priority`
- **WHEN** a node is tagged `urgent`
- **THEN** the node sees the priority from `urgent` and can supply its own priority or note
- **AND** the note authored on `review` is visible in that tag's own viewer and stays unset on the fresh node
- **WHEN** the reader edits the priority on a final project tag and later clears that override
- **THEN** the viewer saves each edit and clearing restores any inherited priority

### Requirement: Keep a concrete node's declarations distinct

A concrete node SHALL be able to own a named, typed declaration. Adding it SHALL affect only that node. Declaration
identity SHALL include the owner. Same-name declarations from different owners SHALL have independently addressable
values. Reusing the name on the same owner SHALL fail.

#### Scenario: A tag and a function each declare priority

- **WHEN** `parse` already inherits `review.priority` and the reader declares a local integer `priority`
- **THEN** the property viewer shows two rows in their respective groups
- **AND** saving 3 on the local row and 1 on the tag row restores the two distinct values after reopening
- **AND** trying to add another local `priority` reports a duplicate and preserves both values
