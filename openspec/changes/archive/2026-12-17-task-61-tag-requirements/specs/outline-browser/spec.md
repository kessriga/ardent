# Spec Delta

## MODIFIED Requirements

### Requirement: Edit a project property declaration

The property viewer SHALL let readers edit the name, description, inline visibility, empty visibility, fixed choices and
formula of properties declared in project configuration or directly on a node. Reference properties SHALL also offer a
target-tag setting. Editing an inherited declaration SHALL update its owner. A final owner SHALL still permit changes to
these settings. The property editor SHALL omit the former required flag.

#### Scenario: Rename a property

- **WHEN** a reader edits the name of a project or node-local declaration and saves a valid unused name
- **THEN** the viewer follows the renamed declaration and existing values and ownership markers keep their meaning after
  reopening
- **AND** a name collision preserves both declarations and their values

#### Scenario: Change inheritance from a function

- **GIVEN** `review.priority` is optional, has the prototype value 3 and two functions carry `review`
- **WHEN** a reader inspects that declaration from either function and clears its `formula` row
- **THEN** functions without a local value show an empty priority and a function's own priority remains visible
- **AND** the review tag retains its value of 3 and restoring the formula reconnects the inheritors

#### Scenario: Change restrictions on a node-local Reference

- **WHEN** a reader edits the target tag on a node's own Reference property
- **THEN** saving updates that declaration and subsequent pickers use the new restrictions
- **AND** a restriction that excludes a saved value produces an error and preserves the previous declaration
- **AND** a scan failure in a saved target’s source preserves the declaration and identifies the file to fix
- **AND** clearing the restriction restores unrestricted choices for that setting

#### Scenario: Open a document with a Reference property

- **WHEN** the reader opens a document or inspects a Reference property
- **THEN** the browser defers loading eligible targets until the reader opens the picker
- **AND** further reference edits in the same document snapshot reuse the target catalog

#### Scenario: Inspect fixed choices

- **WHEN** a reader presses `a` on `allowed-values` for a project or node-local declaration, enters a typed choice and
  saves
- **THEN** the picker immediately offers the new choice in order and still offers it after reopening

### Requirement: Assign or create a tag inline

With a node selected in the source outline, `t` SHALL open a tag name field on that node. The field SHALL accept a
qualified name with or without a leading `#`. Enter on an existing choice SHALL resolve missing required values before
appending the tag and refreshing the outline. A valid unused name SHALL offer creation even when longer names match.

#### Scenario: Assign an existing tag

- **WHEN** the reader presses `t`, types `#review` and completes any required inputs for the existing `#review` on a
  node carrying `#urgent`
- **THEN** the outline immediately shows both tags in assignment order, the node retains its base, and reopening
  restores both tags
- **AND** pressing `t` on a tag reference in the property viewer still opens its definition

#### Scenario: Create a shorter name inline

- **GIVEN** `#reviewer` exists and `#review` does not
- **WHEN** the reader types `review`
- **THEN** the first, selected choice is `Create #review`, followed by `#reviewer`
- **WHEN** the reader chooses creation
- **THEN** the required base field initially selects `#system.tag`. Enter accepts it, or the reader can select any
  existing tag
- **AND** the draft prompts for outstanding required properties as it does for a new child
- **WHEN** the reader completes the draft
- **THEN** the new tag and its assignment appear immediately and survive reopening
- **AND** cancelling before submission leaves both the catalog and the node as they were

### Requirement: Unset a selected property value

The browser SHALL expose `@unset-value`, bound by default to `x` on a property row in the property viewer and inline. It
SHALL clear a writable optional local contribution through its owning writer without applying a default. The action
SHALL be unavailable for required or read-only properties and where the writer cannot represent absence. The declaration
SHALL remain available for another edit.

#### Scenario: Use a type default

- **GIVEN** an optional Integer has no explicit default and its intrinsic default is zero
- **WHEN** a reader presses `x` on a saved priority of 3
- **THEN** the priority becomes unset and the writer stores no zero
- **WHEN** the reader explicitly saves zero
- **THEN** the priority shows zero after reopening

#### Scenario: Clear a constrained priority

- **GIVEN** an optional priority permits 1 through 10, defaults to 5 and holds 3
- **WHEN** the reader presses `x` in the viewer or inline and reopens the project
- **THEN** the priority is unset and the declaration still has its range and default

#### Scenario: Unset a scalar or list

- **WHEN** a reader unsets an inherited optional integer inline, reopens the viewer and inspects the property
- **THEN** the node has no value and its prototype retains its original value
- **WHEN** a reader clears an optional replacement list that contains items
- **THEN** the list is unset and an explicitly saved empty list still displays as `[]`
- **WHEN** the reader unsets the optional fixed choices on a required String property
- **THEN** the property still requires a String and accepts a previously unlisted String
- **WHEN** the reader tries the same action on the required String itself or on a read-only computed row
- **THEN** the stored values stay intact

#### Scenario: Restore visibility

- **WHEN** a reader presses `x` on an optional `show-when-empty` setting with value false
- **THEN** the writer clears the setting without saving an explicit true
- **AND** the browser still follows the visibility rules for a missing setting

#### Scenario: Clear a stored deadline

- **WHEN** the reader presses `x` on a writable Markdown deadline
- **THEN** the supplying view entry loses its deadline field and keeps its identity and unrelated data
- **AND** the Markdown source stays intact and entering an empty date in the ordinary editor still fails

#### Scenario: Reject a stale clear

- **WHEN** another session changes the selected value, makes it required or removes write permission before the clear
- **THEN** Ardent rejects the edit and preserves the current data

#### Scenario: Clear a tag color and retain required settings

- **WHEN** a reader unsets the color of a project tag and reopens the viewer
- **THEN** its labels use the existing uncolored style and its color row accepts another edit
- **WHEN** the selected setting is an argument’s `required`, a property’s `inline` or an action’s `enabled`
- **THEN** its Boolean value is required and the unset action is unavailable

## ADDED Requirements

### Requirement: Inspect and edit tag requirements

The property list and inline rows SHALL mark each required property name with `*` under the existing visibility rules.
The Inspector SHALL distinguish local requirements from inherited ones and name every contributing tag. On an editable
tag the reader SHALL be able to add and remove qualified references in its local `requires` list. The effective list and
its formula SHALL be read-only.

#### Scenario: Inspect overlapping requirements

- **WHEN** a property is required by a base and a directly assigned tag through several paths
- **THEN** the reader sees one mark per displayed row and both contributors in the Inspector
- **WHEN** the reader removes one requirement
- **THEN** the mark remains and the Inspector shows the remaining contributor
- **WHEN** the reader removes the last requirement
- **THEN** both displays lose the mark and the value remains

### Requirement: Complete requirements before assigning a tag

Every assignment path SHALL ask once for each missing required input, prefilled with a valid property default or, if
none is declared, a valid type default. Ardent SHALL leave optional properties alone and skip valid effective values.
Confirming SHALL save the assignment and answers together. Canceling SHALL preserve the node, its views and any draft
tag definition's prior state.

#### Scenario: Assign recurrence to an existing task

- **WHEN** the reader assigns `#task.recurring` to a task with no date or explicit default
- **THEN** the date field starts blank and the reader must supply a valid date
- **WHEN** the reader cancels
- **THEN** neither the tag nor a date appears after reopening
- **WHEN** the reader assigns the tag to another task with an inherited date
- **THEN** the assignment needs no date prompt and the date stays inherited

### Requirement: Initialize missing values when a tag gains a requirement

When a declaration adds a requirement, Ardent SHALL preserve valid effective values and initialize missing writable
inputs with valid defaults without prompting. For each property lacking a valid default it SHALL request one replacement
valid for every affected receiver needing it. It SHALL show the affected count and reject invalid, canceled,
unauthorized or stale edits without changing any declaration or value.

#### Scenario: Initialize a hundred issues

- **GIVEN** 100 issues lack priority and another two have valid local and inherited priorities
- **WHEN** the reader requires priority with a valid default of 5
- **THEN** all 100 receive 5 without a prompt and the other two keep their values and ownership
- **WHEN** the reader changes the default to 7 and reopens the project
- **THEN** the 100 still show 5 and a new issue draft offers 7

#### Scenario: Resolve one missing value across several files

- **GIVEN** a required priority would exclude its intrinsic zero and no explicit default exists
- **WHEN** the reader adds the requirement across several files
- **THEN** one prompt shows how many nodes need a priority and accepts one value valid for all of them
- **AND** a missing date default follows the same rule
- **WHEN** the reader cancels, supplies an invalid value or the affected set changes before confirmation
- **THEN** no part of the edit is saved
