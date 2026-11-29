# stored-view-properties Specification

## Purpose

Let a stored view plugin use facts from the source to choose which fields to show beneath an anchored node.

## Requirements

### Requirement: Supply the anchored node’s source context

For each stored view entry with a resolved anchor, an enabled stored view plugin that exports inline properties SHALL
receive the entry’s validated fields, the target file’s format plugin name, and the target node’s source properties from
the current outline revision. The source properties SHALL exclude contributions from view plugins.

#### Scenario: A component distinguishes siblings

- **WHEN** a test view plugin returns the format name and the value of a source property for an entry anchored to the
  second of two nodes with different values
- **THEN** opening that node’s inline properties shows its format and its own value
- **AND** the first node shows no contribution from that entry

### Requirement: Display optional contributions

Ardent SHALL append the plugin’s inline properties to the source properties of the node selected by the resolved anchor.
An orphan, a disabled or missing plugin, or a stored view plugin without the optional export SHALL contribute no inline
rows to that node. Source properties SHALL remain available.

#### Scenario: A stored view plugin has only the base interface

- **WHEN** the reader opens properties on a node with source properties and an entry from an enabled plugin that
  implements only the base stored view interface
- **THEN** the reader sees the source properties and no inline rows from that plugin

#### Scenario: An orphan has no target

- **WHEN** sync leaves an entry orphaned and the reader opens properties on another node with the same label
- **THEN** that node shows none of the orphan’s properties
