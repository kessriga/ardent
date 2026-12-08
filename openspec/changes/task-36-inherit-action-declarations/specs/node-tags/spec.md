## MODIFIED Requirements

### Requirement: Inherit an intrinsic name

Nodes, tags and property declarations SHALL expose `system.root.name` as a string. A format MAY supply the intrinsic
source name. The fallback name SHALL omit any sibling position added by the outline. A computed display name SHALL
remain independently addressable. `#system.root` SHALL grant `set-property system.root.name` as the default single-line
primary edit. A node SHALL inherit the grant even when its plugin supplies no writable name range.

#### Scenario: Inspect the name of a method and a declaration

- **WHEN** the reader inspects the Rust method displayed as `fn observe`
- **THEN** its name is `observe`
- **AND** inspecting the `rust.vis-item.visibility` property declaration shows its name as `visibility`
