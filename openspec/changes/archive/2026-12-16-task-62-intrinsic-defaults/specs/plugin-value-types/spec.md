# Spec Delta

## ADDED Requirements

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
