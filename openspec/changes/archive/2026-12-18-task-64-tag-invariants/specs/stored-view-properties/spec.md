# Spec Delta

## ADDED Requirements

### Requirement: Check rules against proposed stored values

A view plugin SHALL be able to contribute rules on its mixins through its manifest's `tags` map using the project rule
syntax. For an edit of a stored property, Ardent SHALL check the action's preconditions and validate the plugin-accepted
candidate with all effective invariants before saving. A failed edit SHALL preserve every entry and leave an absent view
file absent.

#### Scenario: An individually valid date would reverse the interval

- **GIVEN** a mixin supplies a stored end date and a rule comparing it with an inherited start date
- **WHEN** the plugin accepts the draft date but it precedes the start
- **THEN** the reader sees the rule message and the node path and the old end date remains
- **WHEN** the reader saves a permitted date
- **THEN** reopening shows the new date on the same entry with its original identity and unrelated fields intact

#### Scenario: Reject the first value

- **WHEN** the first proposed stored value on a node violates a project rule
- **THEN** the rejected edit creates no view entry and leaves the source unchanged
