## ADDED Requirements

### Requirement: Plan and execute a source node edit

The agent SHALL discover and propose the same node edit and property actions as a reader. Review SHALL identify the
action, target and replacement text, preserving the existing approval and stale-revision checks.

#### Scenario: Change a parameter and fill a body

- **WHEN** an agent proposes a change to a parameter declaration or function body
- **THEN** review shows the concrete target and requested change before writing
- **AND** a stale target or an action the plugin no longer offers cannot publish a replacement
