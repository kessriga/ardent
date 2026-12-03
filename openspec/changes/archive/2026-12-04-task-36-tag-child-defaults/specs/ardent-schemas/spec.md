## ADDED Requirements

### Requirement: Store property defaults for a named child

A project MAY store `child-defaults` in a tag definition or tag extension. Each entry SHALL name a required direct child
of that tag and map qualified writable Ardent property keys to typed scalar values. A format tag that disallows
additional children SHALL allow defaults for its existing children. Ardent SHALL reject unknown children, incompatible
values, and properties owned by source. A default SHALL NOT create a stored view entry for each instance.

#### Scenario: Configure the parameter list on every Rust function

- **WHEN** a project sets `tag-extensions.rust.fn.child-defaults.params.root.show-when-empty` to true
- **THEN** Ardent accepts the setting and preserves the Rust source and other tag settings
