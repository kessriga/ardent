# Format components

## ADDED Requirements

### Requirement: Describe and prepare source property edits

A format plugin MAY grant set on named properties, describe argument types and constraints, and prepare one bounded
replacement. Ardent SHALL verify the target and requested value before publishing the edit. Components without this
optional interface SHALL retain their existing scan and create behavior.

#### Scenario: Write outside the selected property

- **WHEN** a plugin proposes an out-of-bounds replacement, changes a sibling, or returns bytes that do not produce the
  requested property at the target
- **THEN** Ardent rejects the edit and preserves the file

#### Scenario: Installed component supports only creation

- **WHEN** the installed component implements the existing create interface and omits the property-edit interface
- **THEN** its prior create requests still work and the outline and agent discover no set action for that component
