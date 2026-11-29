# Spec Delta

## ADDED Requirements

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
