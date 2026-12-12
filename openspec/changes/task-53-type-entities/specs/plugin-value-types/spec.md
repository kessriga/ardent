## ADDED Requirements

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
