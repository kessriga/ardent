# Spec Delta

## ADDED Requirements

### Requirement: Supply rules on a format type

A format plugin SHALL be able to declare invariants and action preconditions on local types in its manifest's `tags` map
using the project rule syntax. Ardent SHALL qualify owners in the plugin namespace, validate the declarations and
enforce the rules in project and single-file browsing. A package without rules SHALL retain its current behavior.

#### Scenario: Edit the same file through two entry points

- **GIVEN** a format plugin declares a rule that requires a section to keep at least one child
- **WHEN** a proposed source edit would empty that section in a project or a single-file browser
- **THEN** both entry points report the same qualified rule and section and preserve the source

#### Scenario: Load a malformed plugin rule

- **WHEN** a format manifest supplies a precondition with a missing message
- **THEN** Ardent identifies the package, type, action and invalid rule and refuses to use the invalid declaration
