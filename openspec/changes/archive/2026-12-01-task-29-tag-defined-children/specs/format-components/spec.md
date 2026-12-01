# Format tag declarations

## ADDED Requirements

### Requirement: Format-owned child declarations and permissions

A format plugin SHALL be able to publish named direct children and independent extension permissions for its type tags.
The host SHALL validate the plugin’s declared layout against the scan that supplied the type, before applying project
contributions. Components that omit this information SHALL retain their current scan behavior and accept no project
extensions to their own definitions.

#### Scenario: Validate the Rust function layout

- **WHEN** the Rust component omits one of the five direct children it declares for a function
- **THEN** the host reports the invalid scan and sync retains the last valid structure for the file

#### Scenario: Open a component with no child declarations

- **WHEN** a scanner supplies kinds without declaring a child layout
- **THEN** its scan can return ordinary nested nodes as before, and a project tag can still add a child to one of them

#### Scenario: Preserve source values after grouping

- **WHEN** a reader inspects two parameters with different written types across two functions
- **THEN** each parameter shows the type for its own source declaration after the function children are grouped
