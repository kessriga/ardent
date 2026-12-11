## ADDED Requirements

### Requirement: Authorize one reviewed semantic rename

The outline and hosted agent SHALL submit the same stable action ID, target, revision and typed new name. A rename grant
on the selected declaration SHALL cover the approved replacements of its resolved references in files permitted by the
project write policy. Ardent SHALL show all replacements before approval, recheck grants and affected revisions, apply
only the approved edit, then sync. A stale or unauthorized edit SHALL reject the entire rename before the first write.

#### Scenario: Rename a method across two files

- **WHEN** a reader renames `Engine::reset` to `restart` and another file calls both `Engine::reset` and `Timer::reset`
- **THEN** the preview includes the declaration and its resolved caller, even when the caller has no rename grant
- **AND** after approval, only the declaration and its resolved call change and both affected files are synced

#### Scenario: Submit the same request through the agent

- **WHEN** the hosted agent proposes the same rename on the same revision
- **THEN** it presents the same replacements for approval and uses the same grant and project write policy
- **AND** cancellation leaves the source files untouched

#### Scenario: One replacement falls outside the write policy

- **WHEN** a server response includes a replacement in an excluded path alongside edits to writable project files
- **THEN** Ardent names the excluded path and rejects the entire rename without changing any file

#### Scenario: An ignored module gains a caller after startup

- **WHEN** a module included by Rust but ignored by Git gains a reference after the server starts
- **THEN** the first rename preview reports the excluded module before asking for approval

#### Scenario: A caller changes after preview

- **WHEN** a caller file changes between preview and approval, or the declaration loses its grant
- **THEN** Ardent rejects the approved edit before writing, preserves the external change and requires a fresh preview

### Requirement: Review and recover module moves

A module rename SHALL preview each independently authorized file or directory move alongside its text edits. Approval
SHALL bind the source, destination and reviewed contents. Publication SHALL preserve unrelated files and refuse occupied
destinations. After interruption, sync SHALL verify progress and complete only the outstanding operations.

#### Scenario: Rename a file-backed module

- **WHEN** a caller renames `mod garden;` to `mod orchard;` and the server proposes moving its module file or directory
- **THEN** the caller sees each old and new path before approval
- **AND** canceling the preview leaves all paths and contents intact

#### Scenario: The move destination or its contents change

- **WHEN** a destination appears or a source in the reviewed directory changes before publication
- **THEN** Ardent reports the conflict and preserves the competing change

#### Scenario: Sync resumes after one module move

- **WHEN** approval has published the text edits and one of two module moves
- **THEN** sync verifies the completed work before applying the pending move and clearing the approval
- **AND** if recovery encounters a conflict, it reports completed and outstanding moves and explains how to withdraw
  approval

#### Scenario: Restoring a captured source across restarts

- **WHEN** recovery or withdrawal restarts after restoring the original name and before flushing both directories
- **THEN** it flushes both affected directories before retiring the capture checkpoint
