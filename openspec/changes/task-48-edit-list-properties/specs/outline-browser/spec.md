# Property editing in the browser

## MODIFIED Requirements

### Requirement: Choose a constrained value

When editing a writable property or supplying a creation field, the browser SHALL offer a keyboard dropdown for Boolean
values, Tag references and nonempty fixed choices. The current value SHALL be selected if it is offered. Unrestricted
text fields SHALL keep the text editor. These dropdowns SHALL use the same borderless menu as the child-type field.

#### Scenario: Select a Boolean or Tag value

- **WHEN** the reader edits a Boolean property without a restriction
- **THEN** the dropdown offers `false` and `true`
- **AND** a Tag property without a restriction offers the known tag IDs
- **AND** a nonempty fixed list restricts choices in declaration order. An empty fixed list uses the ordinary editor or
  eligible Tag choices
- **AND** a required property omits the empty string even if it appears in the declared choices
- **AND** Enter accepts the highlighted option and Esc cancels the draft without writing

### Requirement: Edit a project property declaration

The property viewer SHALL let readers edit the description, inline visibility, empty visibility, required flag, fixed
choices and inherit-value flag of properties declared in project configuration or directly on a node. Reference
properties SHALL also offer a target-tag setting. Editing an inherited declaration SHALL update its owner. A final owner
SHALL still permit changes to these settings.

#### Scenario: Change inheritance from a function

- **GIVEN** `review.priority` is optional, has the prototype value 3 and two functions carry `review`
- **WHEN** a reader inspects that declaration from either function and confirms changing `inherit-value` to false
- **THEN** functions without a local value show an empty priority and a function's own priority remains visible
- **AND** the review tag retains its value of 3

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

- **WHEN** a reader opens `allowed-values` on a project tag or node-local declaration with `e`, adds a typed choice and
  saves
- **THEN** the picker immediately offers the new choice in order and still offers it after reopening

## ADDED Requirements

### Requirement: Edit a writable list in the property viewer

The property viewer SHALL open a draft with the edit binding (default `e`) on a writable list, even when empty. Readers
SHALL be able to append, edit and remove individual items. The viewer SHALL preserve the order and typed values of
untouched items and commit the draft in one save. A final owner SHALL permit edits to existing writable lists. Derived
lists such as an action's eligible targets SHALL retain their inspection behavior.

#### Scenario: Edit a list on a final owner

- **GIVEN** a final project tag declares the choices `todo`, `in review` and `done`
- **WHEN** the reader edits the middle item, appends an item, and then cancels
- **THEN** the picker and project files retain the three original choices in order
- **WHEN** a draft contains an invalid typed item
- **THEN** saving identifies the item and preserves the saved list and its uses

#### Scenario: Start or empty a list

- **WHEN** the reader adds the first item to an empty writable list and saves
- **THEN** the item appears after reopening
- **WHEN** the reader removes that last item and saves
- **THEN** the writable list is empty and can accept another first item

### Requirement: Unset a selected property value

The browser SHALL expose `@unset-value`, bound by default to `x` on a property row in the property viewer and inline. It
SHALL unset any writable optional property through its owner. A list becomes empty. The action SHALL be unavailable for
required or read-only properties. The declaration remains available for another edit.

#### Scenario: Unset a scalar or list

- **WHEN** a reader unsets an inherited optional integer inline, reopens the viewer and inspects the property
- **THEN** the node has its own empty value and its prototype retains the integer
- **WHEN** the reader unsets the optional fixed choices on a required String property
- **THEN** the property still requires a String and accepts a previously unlisted String
- **WHEN** the reader tries the same action on the required String itself or on a computed row
- **THEN** the stored values stay intact

#### Scenario: Clear a tag color and retain required settings

- **WHEN** a reader unsets the color of a project tag and reopens the viewer
- **THEN** its labels use the existing uncolored style and its color row accepts another edit
- **WHEN** the selected setting is `required`, `inline`, `inherit-value` or `enabled`
- **THEN** its Boolean value is required and the unset action is unavailable

### Requirement: Preview the effects of a property edit

An edit that would exclude a saved choice SHALL show its number of uses and offer replacement with a remaining eligible
choice or cancellation. Changing `inherit-value` to false SHALL require confirmation when entities would lose an
inheritance link. The warning SHALL name the declaration, count only the entities that will detach and explain that
re-enabling inheritance will not reconnect them. Inline and viewer edits SHALL use the same effects and confirmation
rules.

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
- **WHEN** a reader switches off inheritance
- **THEN** the warning counts two entities and offers cancellation before any write
- **WHEN** the reader confirms
- **THEN** those two entities own empty values for an optional property, or local copies of their current values for a
  required property, and the third keeps its value
- **WHEN** an edit to the flag would unlink zero entities
- **THEN** the reader can save without an unlink warning
