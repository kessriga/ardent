## MODIFIED Requirements

### Requirement: Permission to extend a tag

`#tag` SHALL declare the Boolean properties `allow-custom-children` and `allow-custom-properties`. Every tag definition
SHALL have an effective value for each. Each permission governs user additions of that kind to that particular
definition. A tag’s own declarations, inherited declarations, values of declared properties and contributions from
another tag SHALL remain available independently.

#### Scenario: Exercise the permissions separately

- **WHEN** a tag permits additional children and forbids additional properties
- **THEN** a user can extend it with a named child, and an attempt to extend it with a property produces a diagnostic
  naming the tag and property
- **AND** reversing the permissions allows the property addition and rejects the child addition

#### Scenario: Apply a project tag to a function

- **WHEN** a user applies `review` to a `rust.fn` node and supplies `review.reviewer` with the value `Ada`
- **THEN** the function retains its four named Rust children and also shows the declared `review` child and reviewer
  value
- **AND** adding that same child or property directly to the locked `rust.fn` definition produces a diagnostic

### Requirement: Resolve source action permissions

A node's type, additional tags and their bases SHALL contribute action grants. A create grant names one child type. A
set grant names one property on its declaring type. Ardent SHALL offer a granted action once when the active format
plugin supports it for the target. An empty child SHALL support an action only when the plugin can identify its source
edit location.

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
