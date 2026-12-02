# Node tags

## MODIFIED Requirements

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

- **WHEN** the Rust plugin grants setting the declared type on a function's empty return child and can locate the
  insertion point
- **THEN** the child offers that action, including when its outline row is hidden
- **AND** a same-named property from an unrelated tag gains no permission
