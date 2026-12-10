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

#### Scenario: A caller changes after preview

- **WHEN** a caller file changes between preview and approval, or the declaration loses its grant
- **THEN** Ardent rejects the approved edit before writing, preserves the external change and requires a fresh preview
