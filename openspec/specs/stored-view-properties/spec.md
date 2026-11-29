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

### Requirement: Edit only an existing writable stored field

Ardent SHALL offer value editing only for an inline row that the enabled view plugin associates with an existing
writable field of its contributing view entry. Source properties, computed rows and contributions from plugins without
edit support SHALL remain read-only. Each editable row SHALL address its own entry and field.

#### Scenario: Two entries contribute the same label

- **WHEN** two entries contribute deadline rows to one node and the reader edits the second row
- **THEN** only the second entry’s deadline changes

#### Scenario: A computed row shares a writable field’s name

- **WHEN** a plugin displays a computed row with the same label as a writable field
- **THEN** the computed row stays read-only

### Requirement: Save the validated replacement

The host SHALL submit the replacement to the owning view plugin for validation before writing. On success it SHALL
persist the new value in the existing entry and preserve the source, entry identity, anchor and unrelated view data.
Canceling or rejecting an edit SHALL leave the stored file byte for byte intact. A stale or unavailable edit target
SHALL produce a diagnostic and SHALL NOT overwrite another edit.

#### Scenario: Reopen after a successful edit

- **WHEN** the reader saves a valid replacement, closes the browser and reopens the project
- **THEN** the same node shows the saved value and the entry retains its ID, creation time, anchor and unrelated fields
- **AND** the source and other entries retain their contents

#### Scenario: Cancel or reject an edit

- **WHEN** the reader cancels a draft or the plugin rejects it
- **THEN** the view file and source retain their original bytes

#### Scenario: Another writer changes the same deadline

- **WHEN** the deadline changes on disk after editing starts and the reader submits the old draft
- **THEN** the browser reports the conflict and the other writer’s value stays on disk
