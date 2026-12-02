# Node tags

## ADDED Requirements

### Requirement: Resolve source action permissions

A node's type, additional tags and their bases SHALL contribute permitted verb and child-type pairs. Ardent SHALL offer
a pair once if any tag declares it and the active format plugin supports it for this source parent. A tag declaration
alone SHALL grant no action on a derived child with no source insertion target.

#### Scenario: Two tags grant the same action

- **WHEN** an inherent impl and an additional tag on that node both grant `create rust.fn`
- **THEN** discovery lists a single action with the Rust plugin's name argument

#### Scenario: A grant reaches an unsupported parent

- **WHEN** a caller assigns a project tag granting `create rust.fn` to a trait impl or a source-free derived child
- **THEN** the node offers no such action and submitting it directly preserves the source
