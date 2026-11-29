# Spec Delta

## MODIFIED Requirements

### Requirement: Duplicate IDs

When two entries have the same ID, the sync SHALL give a new ID to one of them and report the change. It SHALL change
the entry in the view file whose path sorts later, or the later entry when both are in one file. If an invalid plugin
manifest requires sync to preserve one of the files, its entries SHALL keep their IDs. Sync SHALL assign new IDs to
conflicting entries in writable files.

#### Scenario: Same ID after a merge

- **WHEN** `views/docs/spec.md/comments.yaml` and `views/src/engine.rs/comments.yaml` both hold an entry with ID
  `4k2m9qx7tb`
- **THEN** the sync gives a new ID to the entry in `views/src/engine.rs/comments.yaml` and reports both files
