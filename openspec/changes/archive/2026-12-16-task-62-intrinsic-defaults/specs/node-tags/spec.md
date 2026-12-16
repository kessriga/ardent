# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

### Requirement: Control value inheritance on a property declaration

`#system.property` SHALL declare Boolean `inherit-value`, defaulting to true. The viewer and action eligibility SHALL
resolve the same value. An entity follows its provider until its first local edit. When inheritance is off, lookup SHALL
skip prototype values from both type and tags. The declaration, type, constraints, local value, explicit default for the
entity and property default SHALL remain available.

#### Scenario: Edit or unset an inherited value

- **WHEN** a reader edits an inherited list
- **THEN** the editor starts with the effective list and saves the edited list on the entity
- **WHEN** the reader unsets an inherited optional property
- **THEN** the entity records local absence and the provider keeps its value

#### Scenario: Disable inheritance for linked entities

- **WHEN** the reader confirms disabling inheritance
- **THEN** each linked entity owns an empty value for an optional property or a copy of the current typed value for a
  required property
- **WHEN** a linked entity has no resolvable required value
- **THEN** Ardent identifies that entity and preserves the declaration and all saved values

#### Scenario: Review an inheritance change across formats

- **GIVEN** `#system.node` applies a project tag that supplies an optional property, and Markdown and Rust are enabled
- **WHEN** a reader turns off value inheritance for the property
- **THEN** the preview includes linked types and nodes from both formats
- **AND** confirmation detaches each entity listed in that preview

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
- **THEN** their `system.property.inherit-value` values are false, false and true respectively
- **WHEN** a project declares a property with `inherit-value: false` and a prototype supplies a value for it
- **THEN** the instance can inspect the declaration and supply its own value without receiving the prototype's value

#### Scenario: Assign a project property on a tag

- **GIVEN** `review` declares integer `priority` and string `note` with `inherit-value: false`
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
- **WHEN** a reader confirms disabling inheritance, creates E while it is off, then enables it and reopens
- **THEN** B, D and E stay empty and C keeps its own integer
- **AND** a newly constructed entity can inherit A's current integer
