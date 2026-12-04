## MODIFIED Requirements

### Requirement: Format-owned child declarations and permissions

A format plugin SHALL be able to publish named direct children and independent extension permissions for its type tags.
The host SHALL validate the plugin’s declared layout against the scan that supplied the type, before applying project
contributions. Components that omit this information SHALL retain their current scan behavior and accept no project
extensions to their own definitions.

#### Scenario: Validate the Rust function layout

- **WHEN** the Rust component omits one of the four named direct children it declares for a function
- **THEN** the host reports the invalid scan and sync retains the last valid structure for the file

#### Scenario: Open a component with no child declarations

- **WHEN** a scanner supplies kinds without declaring a child layout
- **THEN** its scan can return ordinary nested nodes as before, and a project tag can still add a child to one of them

#### Scenario: Preserve source values after grouping

- **WHEN** a reader inspects two parameters with different written types across two functions
- **THEN** each parameter shows the type for its own source declaration after the function children are grouped

### Requirement: Describe empty syntax for a format type

A format plugin MAY declare a visibility default and an empty spelling for a node type. The host SHALL use these
declarations and the node's source range to distinguish an empty part from written content. A format without these
declarations SHALL retain the ordinary visibility default.

#### Scenario: Identical source text in two different types

- **WHEN** the Rust component reports `()` for an empty parameter list and a written unit return
- **THEN** the empty spelling hides the parameter list and the function shows the written `return-type: ()`
