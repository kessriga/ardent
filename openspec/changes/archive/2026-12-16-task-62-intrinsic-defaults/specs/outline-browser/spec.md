# Spec Delta

## ADDED Requirements

### Requirement: Edit a property's explicit default

The Inspector SHALL let readers set, change and remove the explicit default of a writable project or node-local
property. It SHALL distinguish an omitted default from an explicit value, apply the property's type and restrictions and
keep the intrinsic default read-only. Editing a default SHALL leave existing values intact.

#### Scenario: Change one property's default

- **WHEN** a reader sets the default of `issue.priority` to 5 from its declaration and reopens it
- **THEN** the Inspector shows the explicit 5 and another Integer declaration remains unchanged
- **WHEN** the reader removes that default
- **THEN** the next default request uses the type's zero and no instance value changes

#### Scenario: Recognize an explicit false

- **WHEN** a reader sets an optional Boolean property's default to `false`
- **THEN** the Inspector shows a saved `false` on the declaration and a missing instance value stays blank

## MODIFIED Requirements

### Requirement: Unset a selected property value

The browser SHALL expose `@unset-value`, bound by default to `x` on a property row in the property viewer and inline. It
SHALL clear a writable optional value through its owning writer without applying a default. The action SHALL be
unavailable for required or read-only properties and where the writer cannot represent absence. The declaration SHALL
remain available for another edit.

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
- **WHEN** a reader clears an optional list that contains items
- **THEN** the list is unset and an explicitly saved empty list still displays as `[]`
- **WHEN** the reader unsets the optional fixed choices on a required String property
- **THEN** the property still requires a String and accepts a previously unlisted String
- **WHEN** the reader tries the same action on the required String itself or on a computed row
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
- **WHEN** the selected setting is `required`, `inline`, `inherit-value` or `enabled`
- **THEN** its Boolean value is required and the unset action is unavailable
