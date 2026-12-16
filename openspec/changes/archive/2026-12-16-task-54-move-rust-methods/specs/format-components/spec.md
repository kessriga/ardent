# Spec Delta

## ADDED Requirements

### Requirement: Verify substitutions of enclosing parameters

A format plugin MAY propose substitutions of enclosing generic parameters during semantic Move. The host SHALL accept
only the exact uses within the selected subtree and the corresponding destination parameter names that it can
independently verify. It SHALL reject the entire move if the projected bindings differ. Older components SHALL retain
their existing operations.

#### Scenario: Reject a substitution outside the verified set

- **WHEN** a provider changes an unrelated identifier with the same spelling, changes a comment, supplies a different
  destination name or omits a required substitution
- **THEN** the host reports an invalid move before approval and preserves every file

#### Scenario: Load a component without substitution support

- **WHEN** the installed component supports module moves but cannot propose a required change of parameter names
- **THEN** the outline and agent omit destinations that require substitutions and direct requests fail before approval
- **AND** permitted module moves and moves that need no substitutions remain available
