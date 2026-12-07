# Values and declaration identity

## MODIFIED Requirements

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

### Requirement: Control value inheritance on a property declaration

`#property` SHALL declare Boolean `inherit-value`, defaulting to true. A false value SHALL exclude prototype values from
lookup through both type and tags. The declaration, its type and constraints SHALL remain available. An entity's own
value, an explicit default addressed to it, and the property's own default SHALL remain eligible. The viewer and action
eligibility SHALL use the same resolved value. With inheritance enabled, an entity reads its provider's current value
until its first local edit. Editing a list starts from the effective list. Unsetting a property saves its validated
default on the entity. With inheritance disabled at construction an entity starts independent of prototype values.
Switching inheritance off SHALL detach existing linked entities. An optional property SHALL become locally empty. A
required property SHALL retain its current typed value as a local copy. When a required value cannot be resolved, the
host SHALL identify the entity and preserve the original declaration and values. Enabling it again SHALL apply to newly
constructed entities and SHALL preserve existing owned values, including empty ones.

#### Scenario: Review an inheritance change across formats

- **GIVEN** `#node` applies a project tag that supplies an optional property, and Markdown and Rust are enabled
- **WHEN** a reader turns off value inheritance for the property
- **THEN** the preview includes linked types and nodes from both formats
- **AND** confirmation detaches each entity listed in that preview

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
- **THEN** the viewer saves each edit and the priority stays at zero after reopening and after a prototype edit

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

## ADDED Requirements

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
