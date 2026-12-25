# Spec Delta

## ADDED Requirements

### Requirement: Report static formula errors during sync

`ardent sync` SHALL report static errors in project, enabled plugin and node-local declarations on standard error and
exit with status 1. It SHALL identify the affected owner, property or rule, expression location and cause. An invalid
calculation SHALL preserve authored data and remain accessible for repair even when required. A previous successful
check SHALL NOT hide an error after the declaration, its environment or the checker changes.

#### Scenario: Report independent declaration errors together

- **GIVEN** a project tag has two invalid invariants, an invalid precondition and an invalid property formula
- **WHEN** a reader runs `ardent sync` twice
- **THEN** each run identifies all four declarations once and exits with status 1
- **AND** if a node also declares an invalid formula, sync identifies that error in the same run and preserves the
  authored view and project configuration

#### Scenario: An unused tag declares an invalid optional property

- **GIVEN** no node carries `#issue` and its optional Integer property `issue.count` has the formula `node.name`
- **WHEN** a reader runs `ardent sync` twice
- **THEN** both runs report the String result for `issue.count`, exit with status 1 and leave the configuration intact
- **WHEN** the reader corrects the formula and runs sync again with no other errors
- **THEN** sync exits successfully and no longer reports the type error

#### Scenario: Check an optional formula stored on a node

- **GIVEN** two view entries have the same base and assigned tags but different node-local declarations
- **AND** only the second declaration has a type error and neither entry lists any requirements
- **WHEN** a reader runs `ardent sync`
- **THEN** sync identifies the second node and declaration and preserves the authored view bytes

#### Scenario: An earlier check used a different environment

- **GIVEN** a previous sync accepted a formula and the source files and formula text have not changed
- **WHEN** the supplying plugin changes its return type or a newer checker detects a known type error
- **THEN** sync reports the same error and failure status as a run without cached diagnostics

#### Scenario: Distinguish invalid declarations from data violations

- **WHEN** a valid invariant evaluates to false after an external value edit and no declaration or file has an error
- **THEN** sync reports the violation as a warning and exits successfully
- **WHEN** an external edit instead gives that rule a statically non-Boolean expression
- **THEN** sync reports a declaration error and exits with status 1

#### Scenario: An optional formula fails on new data

- **GIVEN** a dynamic predicate succeeds with no children
- **WHEN** a child makes the predicate fail during evaluation
- **THEN** sync reports the receiver, property and cause and a repeated sync retains the warning
- **AND** removing the child or repairing the expression clears the warning after reevaluation
