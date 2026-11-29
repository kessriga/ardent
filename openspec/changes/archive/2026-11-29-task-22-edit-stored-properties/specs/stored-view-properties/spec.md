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
