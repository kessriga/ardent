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

Ardent SHALL offer stored value editing only for a row that the enabled view plugin associates with an existing writable
field of its contributing view entry, regardless of inline visibility. Source properties, computed rows and
contributions from plugins without edit support SHALL remain read-only as stored values. Each editable row SHALL address
its own entry and field.

#### Scenario: Two entries contribute the same label

- **WHEN** two entries contribute deadline rows to one node and the reader edits the second row
- **THEN** only the second entry’s deadline changes

#### Scenario: A computed row shares a writable field’s name

- **WHEN** a plugin displays a computed row with the same label as a writable field
- **THEN** the computed row stays read-only

#### Scenario: Save a hidden writable field

- **WHEN** a view plugin supplies a non-inline row bound to a declared writable text field and the reader saves a valid
  replacement from the modal
- **THEN** reopening the project shows the replacement in the modal and the inline list still omits the row

### Requirement: Save the validated replacement

The host SHALL submit the replacement to the owning view plugin for validation before writing. On success it SHALL
persist the new value in the existing entry and preserve the source, entry identity, anchor and unrelated view data.
Canceling or rejecting an edit SHALL leave the stored file byte for byte intact. A stale or unavailable target SHALL
produce a diagnostic.

#### Scenario: Reopen after a successful edit

- **WHEN** the reader saves a valid replacement, closes the browser and reopens the project
- **THEN** the same node shows the saved value and the entry retains its ID, creation time, anchor and unrelated fields
- **AND** the source and other entries retain their contents

#### Scenario: Cancel or reject an edit

- **WHEN** the reader cancels a draft or the plugin rejects it
- **THEN** the view file and source retain their original bytes

### Requirement: Serialize property saves under the project lock

The host SHALL hold the exclusive project lock from the time it rereads the edit target until it atomically replaces the
view file. The host SHALL also check the file revision immediately before replacement. A writer outside the lock can
lose a change it saves between that check and replacement.

#### Scenario: Two browsers edit the same deadline

- **WHEN** two browsers start editing the same deadline and the first saves a new value before the second acquires the
  lock
- **THEN** the second reports the conflict, retains its draft and leaves the first browser’s value on disk
