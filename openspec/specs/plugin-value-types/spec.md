# plugin-value-types Specification

## Purpose

Let a plugin define a property value once so editors and formulas can use the same validation rules and operations.

## Requirements

### Requirement: Resolve a declared value type

A property declaration SHALL accept a built-in type or the qualified name of a type supplied by an enabled value plugin.
The inspector SHALL show the declared type and its fields. The plugin SHALL supply the field declarations, validation
rules and signatures of its pure operations. Ardent SHALL report an unknown type with its property name.

#### Scenario: Use a plugin type outside Markdown

- **WHEN** a project enables `datetime` and declares `issue.due` as `datetime.DateTime` and `issue.closed` as Boolean
- **THEN** the inspector identifies the required `date` and optional `time` fields of a populated `due` value
- **AND** the reader can save and reopen both properties on a Rust node with the same node type and tags

#### Scenario: Misspell a type

- **WHEN** a declaration gives `issue.due` the type `datetime.Datetime`
- **THEN** the diagnostic names `issue.due` and the unrecognized type and Ardent preserves the stored value

### Requirement: Validate calendar dates

The `datetime` plugin SHALL accept date entry only in `YYYY-MM-DD` form with ASCII digits and a valid Gregorian calendar
date. A date entered this way SHALL have no time. A reader SHALL be able to correct a rejected draft before saving. An
invalid stored value SHALL produce a diagnostic naming the property and retain its original text.

#### Scenario: Correct a project property

- **WHEN** a reader submits `2027-02-29` for `issue.due`
- **THEN** the editor reports the error and keeps the draft and the last saved value
- **WHEN** the reader corrects it to `2028-02-29` and saves
- **THEN** the property reopens with date `2028-02-29` and time unset

### Requirement: Step a DateTime by one calendar day

The `datetime` plugin SHALL provide `nextDate(DateTime) -> DateTime` and `previousDate(DateTime) -> DateTime`. Each call
SHALL return a fresh value one calendar day forward or backward and preserve the time field exactly, including its
absence. A result outside the four-digit year range SHALL report an error.

#### Scenario: Cross a year boundary with a time

- **WHEN** the plugin receives a value with date `2028-12-31` and time `09:30` for `nextDate`
- **THEN** it returns date `2029-01-01` and time `09:30`
- **AND** applying `previousDate` to that result restores both original fields

#### Scenario: Step outside the supported years

- **WHEN** a formula calls `nextDate` on a property dated `9999-12-31`
- **THEN** the reader sees a range error on the computed property and the stored date stays intact

### Requirement: Supply a property prototype

A value provider MAY declare a local property prototype for a type. Ardent SHALL qualify the prototype in the provider
namespace, derive it from `#system.property` and expose the provider's fields and operations on the type entity.
Conflicting declarations and invalid identifiers SHALL produce diagnostics.

#### Scenario: Use one date prototype for project and view declarations

- **WHEN** the datetime provider supplies `date-property` for DateTime
- **THEN** both `⁘issue.due` declared with `type: datetime.DateTime` and `⁘markdown.task.deadline` inherit from
  `#datetime.date-property` without extra tag assignments
- **AND** the type entity lists date, optional time, nextDate and previousDate

#### Scenario: Omit a specialization

- **WHEN** a provider omits the property prototype
- **THEN** its property declarations use `#system.property`

#### Scenario: Refer to an enabled provider in project configuration

- **WHEN** the project enables datetime directly or through markdown-task
- **THEN** project declarations can use `datetime.date-property` as a base and extend its visibility default
- **AND** a reference to an unknown prototype in that namespace produces a diagnostic

#### Scenario: Discover unrelated actions when a provider fails

- **WHEN** an enabled value component cannot load
- **THEN** sync reports the provider error and action discovery still lists independent source actions
- **AND** edits that need the unavailable provider still require validation before any write

### Requirement: Move a writable DateTime property by one day

The datetime plugin SHALL contribute `>datetime.nextDate` and `>datetime.previousDate` through `⁘system.root.commands`
on `#datetime.date-property`. Each command SHALL use the corresponding pure function and request a single ordinary edit
of the selected property. A command SHALL report success only after the edit succeeds. Neither command SHALL offer a
display-only fallback. Calling the functions from CEL SHALL remain side-effect free.

#### Scenario: Override an inherited date

- **GIVEN** a node inherits a writable date from a tag
- **WHEN** the reader runs Next date
- **THEN** Ardent saves the new date on the node and preserves the tag's value
- **AND** if the inherited date changed before saving, Ardent rejects the edit

#### Scenario: Change a project date

- **GIVEN** a writable `⁘issue.due` holds `2028-02-28` and has type `#datetime.DateTime`
- **WHEN** the reader runs Next date and reopens the project
- **THEN** `⁘issue.due` holds `2028-02-29` and the source file is unchanged
- **AND** Previous date restores `2028-02-28` through the same property edit

#### Scenario: Change a Markdown deadline

- **GIVEN** a checkbox has a writable `⁘markdown.task.deadline` of `2029-01-01`
- **WHEN** the reader runs Previous date on that property
- **THEN** the stored view records `2028-12-31` for that checkbox and other values stay unchanged
- **AND** neither selecting the checkbox itself nor selecting a String property offers the date commands

#### Scenario: Decline an unavailable edit

- **WHEN** the selected date is empty, invalid, read-only or lacks its provider
- **THEN** neither date command is offered and direct invocation reports a reason without writing
- **AND** a formula can still compute the next day from a valid read-only date with its provider available

#### Scenario: Reject a stale edit

- **WHEN** the value, type or permission changes after discovery and before the command saves
- **THEN** the command fails without replacing the current value or reporting a successful edit

#### Scenario: Reject calendar overflow

- **WHEN** the reader requests Next date on `9999-12-31` or Previous date on `0000-01-01`
- **THEN** the reader sees a range error and the saved date stays unchanged

### Requirement: Declare an intrinsic default for each plugin value type

A value plugin that exports defaults SHALL provide exactly one fixed choice per declared type, either absence or
canonical text for a complete value. Ardent SHALL validate the text with the provider and check all required fields. A
provider without the defaults export SHALL supply absence for each type. An unavailable provider SHALL remain an error
for operations that need its validation.

#### Scenario: Leave a DateTime absent

- **WHEN** a caller requests the intrinsic default of `datetime.DateTime`
- **THEN** the provider supplies no date and no time
- **AND** an ordinary attempt to save an empty date string still fails validation

#### Scenario: Accept a complete composite default

- **GIVEN** a test provider declares a day type with a required date and an optional time
- **WHEN** the provider returns the fixed default `2028-02-29` and its parser accepts the same text
- **THEN** the default has date `2028-02-29` and no time on each request, including after reopening

#### Scenario: Reject a malformed default

- **WHEN** a provider exports defaults with a missing, repeated or unknown type, invalid text, a missing required field
  or a parser result that changes the text
- **THEN** Ardent reports the provider and offending declaration, preserves saved values and keeps unrelated providers
  usable

#### Scenario: Load a provider from before the defaults export

- **WHEN** a reader opens a project with an installed value provider that lacks the export
- **THEN** the provider's types have absent defaults and its existing values still open and validate
