# Recovery record for a sibling reorder

## ADDED Requirements

### Requirement: Identify authored views affected by a pending reorder

When a verified reorder changes authored view data, Ardent SHALL persist a private schema-1 record in
`.ardent/.pending-reorder.yaml` before publication. The record SHALL identify the relative source path, its original and
intended revisions, the simultaneous old-to-new node paths, and the original and intended revisions of each affected
view. Recovery SHALL survive removal of the derived cache.

#### Scenario: Recover without cached structures

- **WHEN** a process stops after moving positional siblings and the reader clears `.ardent/cache/` before running sync
- **THEN** sync uses the record and matching file revisions to finish the view updates and removes the record after
  successful publication
- **AND** if the source is byte-identical before and after the move, the persisted record identifies the approved
  permutation
