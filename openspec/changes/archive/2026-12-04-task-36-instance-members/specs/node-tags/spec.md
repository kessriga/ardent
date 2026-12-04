## ADDED Requirements

### Requirement: Inherit an intrinsic name

Nodes, tags and property declarations SHALL expose `root.name` as a string. A format MAY supply the intrinsic source
name. The fallback name SHALL omit any sibling position added by the outline. A computed display name SHALL remain
independently addressable.

#### Scenario: Inspect the name of a method and a declaration

- **WHEN** the reader inspects the Rust method displayed as `fn observe`
- **THEN** its name is `observe`
- **AND** inspecting the `rust.fn.visibility` property declaration shows its name as `visibility`

## MODIFIED Requirements

### Requirement: Resolve source action permissions

A node's type, additional tags and their bases SHALL contribute action grants. A create grant names one child type. A
set grant names one property on its declaring type. Ardent SHALL offer a granted action once when the active format
plugin supports it for the target and it is enabled on that instance. An empty child SHALL support an action only when
the plugin can identify its source edit location.

#### Scenario: Two tags grant the same action

- **WHEN** an inherent impl and an additional tag on that node both grant `create rust.fn`
- **THEN** discovery lists a single action with the Rust plugin's name argument

#### Scenario: A grant reaches an unsupported parent

- **WHEN** a caller assigns a project tag granting `create rust.fn` to a trait impl or a source-free derived child
- **THEN** the node offers no such action and submitting it directly preserves the source

#### Scenario: Return child with no written type

- **WHEN** a reader looks for a return child on a function with no annotation
- **THEN** the function has no such child or child-level grant

#### Scenario: Function with no written return type

- **WHEN** a function has no return annotation and the Rust plugin can locate its insertion point
- **THEN** the function offers `set return-type` through the grant on `rust.fn`
- **AND** a same-named property from an unrelated tag gains no permission
