# ardent-schemas

## MODIFIED Requirements

### Requirement: Store a local deletion restriction

A node's anchored `disabled-actions` list SHALL accept the action key `delete-node`. Re-enabling deletion SHALL clear
only that restriction. Existing entries that omit the key SHALL continue to use the inherited grant and the owning
format's support.

Ardent SHALL treat stored `create TYPE` and `delete` restrictions as `create-node TYPE` and `delete-node` restrictions.
Stored `set-content`, `edit-contents` and `set-contents` restrictions SHALL disable `set-property system.node.content`.

#### Scenario: Reopen a node with two restrictions

- **WHEN** a reader disables deletion and a property action on a node, reopens the project and re-enables deletion
- **THEN** the supported delete action becomes available again and the property action remains disabled

#### Scenario: Honor an existing contents restriction

- **WHEN** a node has a stored `disabled-actions` entry for a retired content verb
- **THEN** discovery omits the content property edit and direct execution rejects it for that node

## ADDED Requirements

### Requirement: Store the target tag on a reference type

A reference restriction SHALL be stored on the reference type descriptor. It SHALL apply to each item of a list of
references. An unrestricted reference or list MAY use its existing type name.

#### Scenario: Round-trip a restricted reference

- **WHEN** the reader saves a reference type with the target tag `review`
- **THEN** the property stores `value-type: {reference: {target-tag: review}}`
- **AND** a list stores `value-type: {list: {reference: {target-tag: review}}}`
- **AND** previously saved declarations with `target-tag` alongside `value-type` retain the same restriction when read
