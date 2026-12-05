# Creation signature metadata

## ADDED Requirements

### Requirement: Describe the arguments of a concrete creation choice

The host SHALL accept an ordered signature for each supported child type at the selected parent and source revision. A
format SHALL be able to supply each trailing argument's name, description, value type, required flag and applicable
constraints. The same metadata SHALL be available to the outline and hosted agent. The host SHALL reject duplicate
choices or argument names and malformed metadata before offering the action.

#### Scenario: One child tag has two signatures

- **WHEN** a reader inspects field creation on a named struct and on a tuple struct
- **THEN** the Rust component supplies two required arguments for the first parent and one for the second
- **AND** the host passes the selected child type and only the trailing values to the component preparing the insertion

#### Scenario: Load a component with the earlier creation interface

- **WHEN** a format component supplies ordered argument names and required flags without descriptive metadata
- **THEN** its existing creates keep their order, String inputs, required flags and available constraints
- **AND** the reader can enter the arguments even when the plugin supplies no description
