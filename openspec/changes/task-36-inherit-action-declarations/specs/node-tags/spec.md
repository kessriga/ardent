## MODIFIED Requirements

### Requirement: Resolve source action permissions

Each tag SHALL declare the qualified child types it grants for creation and the qualified properties it grants for
editing. Each selector's allowed values SHALL resolve grants from the node's type, its additional tags and their bases.
Each distinct grant SHALL identify all declaring tags. Execution requires permission and plugin support on the target.
An empty child requires an edit location from the plugin.

#### Scenario: Two tags grant the same action

- **WHEN** an inherent impl and an additional tag both grant creation of `rust.fn`
- **THEN** the effective list contains one `rust.fn` choice with both declaring tags, and choosing it on the impl
  resolves the Rust plugin's name argument

#### Scenario: A grant reaches an unsupported parent

- **WHEN** a project tag grants creation of `rust.fn` on a trait impl or a source-free derived child
- **THEN** the reader can inspect the grant, and direct submission fails with the source intact

#### Scenario: Return child with no written type

- **WHEN** a reader looks for a return child on a function with no annotation
- **THEN** the function has no such child or child-level grant

#### Scenario: Function with no written return type

- **WHEN** a function has no return annotation and the Rust plugin can locate its insertion point
- **THEN** the function offers `set-property return-type` through the grant on `rust.fn`
- **AND** a same-named property from an unrelated tag gains no permission

#### Scenario: Inspect the packaged format tags

- **WHEN** a reader inspects any Rust or Markdown tag's effective choices
- **THEN** the two selectors account for every property and child type granted by that tag or its bases
- **AND** a declared field or structural child alone confers no permission to set it or create it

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
