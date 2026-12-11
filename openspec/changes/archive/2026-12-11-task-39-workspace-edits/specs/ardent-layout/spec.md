## ADDED Requirements

### Requirement: Retain an approved workspace edit across restarts

Before its first source write, Ardent SHALL save the approved workspace edit in `.ardent/.pending-workspace-edit.yaml`.
The record SHALL identify the original and expected source, each replacement and its location, and the inputs for
checking the grant and reference resolution. Private per-user verification data SHALL bind the record to the project and
the approval. Preview and cancellation SHALL preserve any existing record.

#### Scenario: Restart during an approved rename

- **WHEN** the declaration reaches disk and the process stops before writing a caller
- **THEN** the next project sync verifies the record and recognizes the completed declaration
- **AND** before writing the pending caller, it rechecks the approved source scope, grant and resolution inputs
- **AND** after all approved writes reach disk, sync clears the record and a repeated sync preserves the source

#### Scenario: A pending caller changes

- **WHEN** recovery finds that a caller matches neither its original nor its approved contents
- **THEN** it preserves the caller and the record, identifies the conflict and reports which replacements reached disk

#### Scenario: An interrupted write leaves the original bytes at the destination

- **WHEN** recovery finds the original bytes in a file whose publication started
- **THEN** it uses private progress and file identity to distinguish an unexchanged candidate from a restored file
- **AND** if it cannot establish which occurred, it preserves the files and reports the conflict

#### Scenario: A copied or altered record lacks the original approval

- **WHEN** sync cannot verify a recovery record for this project and approving user
- **THEN** it reports the verification failure and preserves the source files and the record

#### Scenario: The approving user abandons a conflicting edit

- **WHEN** the approving user runs `ardent action abandon-workspace-edit` in the project
- **THEN** Ardent consumes that approval under the project lock and removes its pending record, even if the project copy
  was lost
- **AND** completed writes, pending source files and intervening edits keep their current contents
- **AND** a later sync can refresh the outline and a restored copy of the old record cannot authorize writes

## MODIFIED Requirements

### Requirement: User data and cache

`.ardent/` SHALL hold user data in `config.yaml`, `plugins/`, and `views/`, and derived data only in `cache/`. Ardent
SHALL initialize `.ardent/.gitignore` with `/cache/` and `/.pending-workspace-edit.yaml`. Before recording approval in
an existing project it SHALL protect the record from ordinary Git staging and preserve the user's ignore rules. Only the
approving user SHALL have access to the staged and published recovery record.

#### Scenario: Git status after a sync

- **WHEN** a sync has written structure files and the backlink index in a git repository
- **THEN** `git status` lists no file under `.ardent/cache/`

#### Scenario: A workspace write stops in an existing project

- **WHEN** an approved edit leaves a recovery record in a project initialized with only `/cache/` ignored
- **THEN** ordinary Git staging omits the private record and preserves existing ignore rules
