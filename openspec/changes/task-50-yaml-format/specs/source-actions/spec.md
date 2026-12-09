# source-actions

## MODIFIED Requirements

### Requirement: Discover and invoke actions without interaction

Callers SHALL be able to list and invoke actions on a node path without a terminal. Discovery SHALL list permitted
verbs, arguments and selector values. Create SHALL accept the child type followed by initialization values in preview
order. Missing or invalid properties SHALL fail before any write.

#### Scenario: Use an earlier action spelling

- **WHEN** the CLI advertises `create-node` and `delete-node`
- **THEN** it also accepts `create` and `delete` for these operations
- **AND** callers edit contents through `set-property system.node.content`; the retired content verbs are rejected

#### Scenario: An agent creates a named function

- **WHEN** a caller lists actions for an inherent Rust impl and submits the advertised `create-node rust.fn reset`
  request for its node path with standard input closed
- **THEN** the request succeeds without reading input and sync shows a direct child labeled `fn reset`

#### Scenario: An incomplete request cannot start an edit

- **WHEN** a caller submits `create-node rust.fn` to an eligible node
- **THEN** the request fails with a diagnostic identifying the missing name and the source bytes stay identical

### Requirement: Edit a source node’s name or contents

The `system.node.edit-action` default SHALL select the single-line `@set-property system.root.name` grant from
`#system.root`. A format MAY select a granted source property and provide a single-line or multiline editor for each
offered content edit. Discovery SHALL require an effective grant and a concrete edit offer. The host SHALL apply the
requested text only at the granted range in the reviewed revision, using the plugin to encode the property value,
preserve unrelated nodes and return the resulting node path.

#### Scenario: Change a Rust parameter name or type

- **WHEN** a function contains `mut count: u32`
- **THEN** its parameter offers `set-property name` and `set-property declared-type`
- **AND** changing the name affects only its declaration, including when the function body refers to the old spelling
- **AND** a receiver or destructuring pattern offers no single-identifier name edit

#### Scenario: Replace a written body

- **WHEN** a reader or approved agent submits text for a written function body, including `{}`
- **THEN** the Rust plugin identifies the range between the braces and the host preserves the braces and surrounding
  source
- **AND** the written body may gain or lose nested nodes
- **AND** a bodyless signature offers no body edit

#### Scenario: Change a parameter name from its property

- **WHEN** a reader edits a writable parameter’s `system.root.name` in the property viewer or an agent submits the same
  `set-property` action
- **THEN** the host updates the identifier and returns the resulting node path

#### Scenario: Edit the receiver through the outline or an approved plan

- **WHEN** a reader presses the outline edit key on an editable Rust receiver
- **THEN** the editor opens its current `receiver-form`, and saving applies the same revision-bound `set-property`
  action that an approved agent plan uses
- **AND** disabling that action on the instance also disables its outline shortcut
