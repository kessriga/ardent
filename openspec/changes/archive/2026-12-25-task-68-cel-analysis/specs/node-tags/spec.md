# Spec Delta

## ADDED Requirements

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

## RENAMED Requirements

- FROM: `### Requirement: Resolve required declarations on a prospective node`
- TO: `### Requirement: Resolve stored inputs on the proposed outline`

## MODIFIED Requirements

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

### Requirement: Choose the type of a project tag

A project tag SHALL have one base. The reader MAY choose any existing tag as its base. Omitting the base selects
`#system.tag`. A project tag MAY omit its color and list additional contributing prototypes in `tags`.

#### Scenario: Create a project hierarchy

- **WHEN** a reader creates `#bug` with base `#issue`, which declares a required `severity` with no default
- **THEN** creation completes without requesting severity and the base link opens `#issue` after reopening
- **AND** a node that inherits the requirement without a value shows the missing severity in the error outline
- **AND** a different new tag may choose a structural base such as `#markdown.checkbox` or the built-in `#system.root`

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
