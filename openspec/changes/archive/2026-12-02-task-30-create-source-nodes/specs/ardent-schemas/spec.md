# Ardent schemas

## ADDED Requirements

### Requirement: Declare permitted source actions on project tags

A project tag definition SHALL accept an optional `actions` list. Each create declaration SHALL be a sequence of the
verb `create` and one qualified child type. Each invocation supplies its own type-specific arguments. An omitted list
SHALL contribute no actions.

#### Scenario: Declare permission without fixing the function name

- **WHEN** a project tag in `tag-definitions` contains `actions: [[create, rust.fn]]`
- **THEN** the tag grants permission to request creation of a Rust function wherever the Rust plugin supports it

#### Scenario: Reject an invocation stored as a declaration

- **WHEN** a tag contains `actions: [[create, rust.fn, reset]]`
- **THEN** Ardent reports the invalid declaration and its owning tag and preserves the authored YAML
