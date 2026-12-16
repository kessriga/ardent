## MODIFIED Requirements

### Requirement: Edit a project property declaration

The property viewer SHALL let readers edit the name, description, inline visibility, empty visibility, required flag,
fixed choices and formula of properties declared in project configuration or directly on a node. Reference properties
SHALL also offer a target-tag setting. Editing an inherited declaration SHALL update its owner. A final owner SHALL
still permit changes to these settings.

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

### Requirement: Edit a writable list in the property viewer

The viewer SHALL unfold writable lists and fixed choices into typed rows. On an editable item, `e` SHALL edit that
occurrence and `d` (delete-property) SHALL remove it. Both SHALL preserve the order and values of other items. On a list
header or anywhere inside a list, `@append-list-item` SHALL append to the nearest enclosing list if it is writable. The
viewer and inline rows SHALL bind `a` to `@append-list-item` and `o` to `@add-property` by default.

#### Scenario: Declare a property while a list item is selected

- **WHEN** the reader presses `o` on a list item in the viewer of a node or tag that accepts declarations
- **THEN** the declaration form opens for that node or tag
- **AND** the list keeps its items
- **WHEN** the reader rebinds append in property navigation
- **THEN** the declaration shortcut keeps its binding

#### Scenario: Declare a list on a node or tag

- **WHEN** the reader selects `List` in the value type picker
- **THEN** the next picker offers String, Boolean, Integer, Number, Tag and Reference as item types
- **AND** selecting an item type continues to the restriction prompt and determines the type of the saved list

#### Scenario: Create a restricted list

- **WHEN** the reader creates a List of String with fixed choices `asdf` and `zcxv`
- **THEN** the declaration offers both choices and its owner starts with both items in the entered order
- **WHEN** the reader removes the second item and reopens the viewer
- **THEN** unfolding the property shows only `asdf` and the picker still offers both choices

#### Scenario: Inspect a saved list with fixed choices

- **GIVEN** item.2 has an empty List of String with two allowed choices
- **WHEN** the reader opens the property viewer
- **THEN** the list has no item rows and the declaration's `allowed-values` lists both choices
- **WHEN** the reader appends `zcxv` and reopens the viewer
- **THEN** unfolding the property shows the single saved item `zcxv`

#### Scenario: Repair a required Reference list

- **GIVEN** two items in a required Reference list point to targets that lost their required tag
- **WHEN** the reader corrects one item
- **THEN** the editor prompts for the other unavailable item
- **AND** confirming a valid list saves all corrections together, while cancelling preserves the original list

#### Scenario: Show a literal String item

- **WHEN** a reader moves the cursor away from a String list containing `@[notes.md#item.2]`
- **THEN** its header, item row and fixed-choice picker show the literal String

#### Scenario: Select a list header

- **WHEN** the reader presses `e` on a list header
- **THEN** the header stays selected and no editor opens
- **WHEN** the reader presses a list command on a derived list
- **THEN** the underlying data stays unchanged

#### Scenario: Edit a list on a final owner

- **GIVEN** a final project tag declares the choices `todo`, `in review` and `done`
- **WHEN** the reader unfolds the choices, edits the middle item and presses Esc
- **THEN** reopening shows the original three choices in order
- **WHEN** the reader enters an invalid typed item
- **THEN** the editor identifies the item and preserves the saved list and its uses

#### Scenario: Start or empty a list

- **WHEN** the reader adds the first item to an empty writable list and saves
- **THEN** the item appears after reopening
- **WHEN** the reader removes that last item and saves
- **THEN** the local list is empty and can accept another first item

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
- **WHEN** the selected setting is `required`, `inline` or `enabled`
- **THEN** its Boolean value is required and the unset action is unavailable

### Requirement: Preview the effects of a property edit

An edit that would exclude a saved choice SHALL show its number of uses and offer replacement with a remaining eligible
choice or cancellation. Inline and viewer edits SHALL use the same confirmation rules for choice replacement. Changing,
clearing or restoring a formula SHALL take effect without an inheritance preview or confirmation. Other receivers SHALL
keep their local contributions.

#### Scenario: Replace an option in use

- **GIVEN** two saved uses of `review.state` are `done` and the other choices are `todo` and `closed`
- **WHEN** the reader removes `done` from the draft
- **THEN** the prompt counts two uses and offers the remaining choices or cancellation
- **WHEN** the reader chooses `closed` and saves
- **THEN** reopening shows both uses as `closed` and the picker offers `todo` and `closed`
- **WHEN** removing a choice leaves every saved use valid, including removal of the last fixed choice
- **THEN** the reader can save without a replacement prompt

#### Scenario: Unlink only entities that inherit

- **GIVEN** two entities inherit a property and a third already owns a value
- **WHEN** a reader clears the formula
- **THEN** the first two stop displaying the inherited value and the third keeps its own
- **AND** no confirmation appears and no entity acquires a new local override
- **WHEN** the reader restores the formula
- **THEN** the first two resume inheritance and the third still owns its value

#### Scenario: Switch between union and replacement

- **GIVEN** a receiver stores `[c]` and inherits `[a, b]` under `union(this)`
- **WHEN** a reader saves `replace(this)`
- **THEN** the receiver shows `[c]` immediately without a confirmation prompt
- **WHEN** the reader switches back to `union(this)`
- **THEN** the receiver shows `[a, b, c]` and still stores only `[c]`

## ADDED Requirements

### Requirement: Inspect effective and local property values

The Inspector SHALL distinguish the effective value on the property from the receiver's typed local `value` and the
effective `formula` on its declaration. Reading `value` again SHALL refer to the same local value and the Inspector
SHALL stop unfolding it. The Inspector SHALL distinguish an explicit clear from an inherited setting. Writable local
inputs SHALL retain their existing type, choice, permission and writer checks.

#### Scenario: Inspect a calculated value

- **WHEN** a property with local value 4 and formula `this.value * 2` is inspected
- **THEN** the property shows 8, its `value` row shows 4 and its `formula` row shows the expression
- **WHEN** the reader edits the writable local value to 5
- **THEN** the property shows 10 and the local row shows 5 without an additional nested `value` row
- **AND** a provider that exposes only a read-only result gains no writer

#### Scenario: Edit a union without taking ownership of inherited items

- **GIVEN** a node inherits `[a, b]` and contributes `[b, c]` to a union
- **WHEN** the reader inspects the property
- **THEN** the property displays `[a, b, c]` and its local editor contains only `[b, c]`
- **AND** the inherited contribution remains visible and the reader cannot delete `a` locally
- **WHEN** the reader deletes the local `b` and appends `d` inline
- **THEN** reopening shows `[a, b, c, d]` with local value `[c, d]`
- **WHEN** the reader clears the optional local contribution
- **THEN** only `[a, b]` remains visible and the provider is unchanged

### Requirement: Restore an inherited value or formula

Ardent SHALL offer `@restore-value` in the viewer and inline for a writable local override or explicit absence where the
writer can restore inheritance. The action SHALL remove the override, resolve the property again and retain its
declaration. It SHALL apply to the selected value or formula independently. A stale, unauthorized or invalid restore
SHALL leave all data unchanged.

#### Scenario: Restore from an empty row

- **WHEN** a reader clears an inherited optional priority with `x` and reopens its empty row
- **THEN** the reader can invoke `@restore-value` to see the provider's current priority
- **AND** the action becomes unavailable once no local override remains

#### Scenario: Restore the formula independently

- **WHEN** a reader clears `formula` on an editable declaration with a local list
- **THEN** its receivers use only their own contributions and the declaration shows an explicit clear
- **WHEN** the reader uses `@restore-value` on that formula row
- **THEN** the inherited formula reappears and local lists remain unchanged

#### Scenario: Recheck a restore before writing

- **WHEN** another session changes the local contribution, formula or write permission before restoration
- **THEN** the browser reports a stale edit and preserves the newer state
