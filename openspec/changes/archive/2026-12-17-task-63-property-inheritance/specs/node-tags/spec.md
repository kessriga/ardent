## MODIFIED Requirements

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

## ADDED Requirements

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
