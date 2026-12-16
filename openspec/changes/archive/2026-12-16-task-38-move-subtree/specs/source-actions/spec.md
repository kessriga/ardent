## ADDED Requirements

### Requirement: Choose an eligible destination parent

Project discovery SHALL show the selected subtree and eligible parents by node path, including the current parent and
tracked file roots where valid. The current parent SHALL offer sibling placements. Reparenting SHALL take a destination
node path and place the subtree at the new parent’s insertion point. Direct requests SHALL pass the same checks as
discovery.

#### Scenario: Choose another file or the current parent

- **WHEN** a caller lists actions for a movable section with a sibling and an eligible destination file root
- **THEN** the caller sees the existing sibling placements and the destination file path
- **AND** the caller can preview `move-node into <parent>` for that root without supplying a sibling

#### Scenario: Bypass the destination picker

- **WHEN** a caller submits a file root as source, a destination within the subtree, an untracked file or an
  incompatible format
- **THEN** Ardent identifies the invalid selection and preserves all source and authored data
- **AND** a sibling placement naming a node under another parent still fails

### Requirement: Verify one reviewed relocation

Both callers SHALL see every replacement before approval. Ardent SHALL independently verify source scope, destination,
grants, write policy, affected revisions and the projected result before publishing. The approved edit SHALL contain
only the relocation, required boundary changes and authorized repairs. Cancellation or rejection before publication
SHALL leave all files intact.

#### Scenario: Reparent within one file

- **WHEN** the reader approves a move from one parent to another earlier in the same file
- **THEN** the result contains the subtree exactly once at the intended parent with descendants, documentation and
  attributes intact
- **AND** unrelated bytes and sibling order are unchanged

#### Scenario: Reject an edit outside the project write policy

- **WHEN** a required repair would change an excluded file
- **THEN** Ardent names the path before offering approval and leaves every file intact

#### Scenario: Change an input after preview

- **WHEN** the destination changes, a grant expires, a new caller appears or the write policy changes
- **THEN** approval fails before the first write and identifies the stale or denied input
- **AND** Ardent requires a fresh preview for a changed edit

#### Scenario: Additional semantic evidence leaves the edits unchanged

- **WHEN** a fresh check discovers a different caller or dependency target but proposes the same edits
- **THEN** Ardent rejects the old approval before writing or resuming publication
- **AND** a different order of the same reference locations does not invalidate approval

#### Scenario: Return a result in another file

- **WHEN** the approved transfer from one file to another succeeds
- **THEN** the action returns the destination node path and revision, even if a different node occupies the old path
