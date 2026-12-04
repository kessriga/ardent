## MODIFIED Requirements

### Requirement: Resolve source action permissions

A node's type, additional tags and their bases SHALL contribute action grants. A create grant names one child type. A
`set-property` grant names one property on its declaring type. Ardent SHALL offer a granted action once when the active
format plugin supports it for the target and it is enabled on that instance. An empty child SHALL support an action only
when the plugin can identify its source edit location.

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
- **THEN** the function offers `set-property return-type` through the grant on `rust.fn`
- **AND** a same-named property from an unrelated tag gains no permission

### Requirement: Built-in tag hierarchy

The sole root, `#root`, SHALL have no type. The type of `#tag` SHALL be `#root`. Other tag definitions SHALL have type
`#tag` and MAY declare additional contributing prototypes in `tags`. Every inheritance path SHALL terminate at `#root`.
The predefined `#tag` SHALL declare the color of a custom tag. Every custom tag SHALL supply its own color. Built-in and
plugin type tags SHALL have no color value.

#### Scenario: Validate a project tag declaration

- **WHEN** a project declares `urgent` with a valid color
- **THEN** it can label a node, while the definitions of `root`, `tag` and `markdown.checkbox` require no color value
- **AND** a node carrying `urgent` uses that tag's color for its suffix without acquiring a color value of its own

#### Scenario: Reject an invalid hierarchy

- **WHEN** a project redefines a reserved tag, references an unknown prototype, introduces a cycle, or declares a custom
  tag without a valid color
- **THEN** Ardent identifies the offending declaration and reason and preserves the authored YAML

### Requirement: Inherit an intrinsic name

Nodes, tags and property declarations SHALL expose `root.name` as a string. A format MAY supply the intrinsic source
name. The fallback name SHALL omit any sibling position added by the outline. A computed display name SHALL remain
independently addressable. `#root` SHALL grant `set-property root.name` as the default single-line primary edit. A node
SHALL inherit the grant even when its plugin supplies no writable name range.

#### Scenario: Inspect the name of a method and a declaration

- **WHEN** the reader inspects the Rust method displayed as `fn observe`
- **THEN** its name is `observe`
- **AND** inspecting the `rust.vis-item.visibility` property declaration shows its name as `visibility`
