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

#### Scenario: A copied or altered record lacks the original approval

- **WHEN** sync cannot verify a recovery record for this project and approving user
- **THEN** it reports the verification failure and preserves the source files and the record
