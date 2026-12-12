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
