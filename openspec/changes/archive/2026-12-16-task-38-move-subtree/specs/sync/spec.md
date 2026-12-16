## ADDED Requirements

### Requirement: Follow a verified subtree across parents and files

Sync SHALL refresh every affected file together and use the verified mapping for the moved node, descendants and
displaced nodes. Each view entry SHALL follow its anchor into the owning source file’s view with its identity, tags,
properties and action restrictions intact. Incoming and outgoing references, including project references, SHALL retain
their targets. Backlinks SHALL reflect the resulting paths.

#### Scenario: An old node path still resolves

- **GIVEN** two numbered siblings have identical text, distinct deadlines and incoming references from another file
- **WHEN** the first subtree moves across files and the second takes its old path
- **THEN** after reopening, each node and its descendants retain their own saved entries and restrictions
- **AND** the moved entries occur only in the destination views and each backlink identifies the correct origin

#### Scenario: Resume an interrupted view transfer

- **WHEN** all source replacements have committed but only some view updates have reached disk
- **THEN** sync completes the matching authored updates once before ordinary path resolution can rebind the entries
- **AND** a conflicting view edit is preserved and reported with its path and sufficient evidence to resume

### Requirement: Distinguish a committed move from a failed refresh

After all approved source replacements commit, Ardent SHALL report a subsequent sync failure as a committed move with a
refresh error. Retrying sync SHALL leave the committed source unchanged.

#### Scenario: Retry after a refresh error

- **WHEN** the destination and all callers have reached disk but refresh fails
- **THEN** the caller learns that the move landed and can retry sync
- **AND** a successful retry refreshes the affected outlines without repeating insertion, removal or caller edits
