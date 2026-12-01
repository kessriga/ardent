## ADDED Requirements

### Requirement: Describe empty syntax for a format type

A format plugin MAY declare a visibility default and an empty spelling for a node type. The host SHALL use these
declarations and the node's source range to distinguish an empty part from written content. A format without these
declarations SHALL retain the ordinary visibility default.

#### Scenario: Identical source text in two different types

- **WHEN** the Rust component reports `()` for an empty parameter list and a written unit return
- **THEN** the empty spelling on the parameter type matches the list and the return type still has content
