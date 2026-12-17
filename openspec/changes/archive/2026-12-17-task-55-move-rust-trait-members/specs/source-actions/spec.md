# Spec Delta

## MODIFIED Requirements

### Requirement: Verify one reviewed relocation

Both callers SHALL see every replacement before approval. Ardent SHALL independently verify the source scope,
destination, move and receipt grants for each subtree, write policy, affected revisions and the projected result before
publishing. One approval SHALL cover only the selected subtree, its required related moves, boundary changes and
authorized repairs. Cancellation or rejection before publication SHALL leave all files intact.

#### Scenario: Confirm a move without requiring a build

- **WHEN** Ardent has applied the reviewed source changes and completed sync
- **THEN** Ardent SHALL report success to the outline and agent without requiring a build
- **AND** success does not guarantee compilation. The user or agent checks the result with the project’s build and
  tests.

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
- **THEN** the action returns the selected node’s new node path and revision, even if a different node occupies the old
  path

#### Scenario: Deny one related move

- **WHEN** a required implementation member lacks a move grant, its receiving block denies receipt or its file is
  excluded from writes
- **THEN** the outline and agent identify the denied edit and offer no approval for the remaining edits
- **AND** all source files, views and project settings remain unchanged

#### Scenario: Cancel a review across files

- **WHEN** either caller reviews a declaration and two related moves in different files
- **THEN** one review shows every source and destination, the corresponding edits and all affected callers that need
  repairs
- **AND** declining the review leaves every file intact

#### Scenario: A new implementation inherits the default after preview

- **WHEN** a new implementation would gain the default but would leave all proposed replacements unchanged
- **THEN** Ardent rejects the previous approval before writing or resuming publication and identifies the changed scope

#### Scenario: Recover related moves together

- **GIVEN** the declaration and two definitions have distinct view entries and incoming references
- **WHEN** publication stops after a partial write and the reader runs sync with matching inputs
- **THEN** sync completes only pending writes and every moved node retains its own view entries and references
- **AND** another sync duplicates neither a definition nor a view entry
