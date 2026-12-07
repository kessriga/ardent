# Recovery record for a sibling reorder

## ADDED Requirements

### Requirement: Identify authored views affected by a pending reorder

Before publishing a reorder that changes authored data, Ardent SHALL save a private schema-2 record in
`.ardent/.pending-reorder.yaml`. The record SHALL store the relative source path, the original and intended source
hashes and file identities, the old-to-new node paths, and the original and intended hashes of each affected view.
Recovery SHALL survive removal of the derived cache.

#### Scenario: Recover without cached structures

- **WHEN** a process stops after moving positional siblings and the reader clears `.ardent/cache/` before running sync
- **THEN** sync uses the record and matching file revisions to finish the view updates and removes the record after
  successful publication
- **AND** if the source is byte-identical before and after the move, the persisted record identifies the approved
  permutation and records the same file identity for both revisions

#### Scenario: An external replacement has the intended bytes

- **WHEN** another program replaces the source recorded in a schema-2 receipt with a different file containing the
  intended bytes before recovery
- **THEN** sync reports the source conflict and retains the receipt and authored views

#### Scenario: Recover a record from an earlier version

- **WHEN** a schema-1 record exists
- **THEN** sync uses its recorded content hashes to recover the pending reorder
