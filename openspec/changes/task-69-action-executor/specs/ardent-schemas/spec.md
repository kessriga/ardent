## ADDED Requirements

### Requirement: Preserve the checked heading replacements

Before saving a heading rename that affects other files, Ardent SHALL flush a private schema 1
`.ardent/.pending-reorder.yaml` receipt. Its `heading` mapping SHALL contain a `checksum` for the whole plan and
`replacements` with each file's original hash or absence and final text and hash or removal. Moves SHALL include
destinations and any intermediate text and hash. Ardent SHALL continue to read earlier receipts.

#### Scenario: An interruption drops the last replacement

- **WHEN** a receipt loses a complete file entry but still parses as YAML
- **THEN** sync reports the checksum mismatch and keeps the receipt without applying any replacements

#### Scenario: An earlier heading receipt lists replacements directly

- **WHEN** a schema 1 receipt lists the files under `heading` without a checksum
- **THEN** sync checks the individual revisions and resumes the saved plan

#### Scenario: An interruption leaves a view with both incoming and outgoing entries

- **WHEN** a rename stops after adding incoming entries to a view that also sends entries elsewhere
- **THEN** sync recognizes the recorded intermediate revision, checks each destination and saves the final view
- **AND** an edit to a destination preserves the external changes, the pending originals and the receipt

#### Scenario: A replacement cannot be recovered exactly

- **WHEN** the encoded record exceeds 64 MiB or reading it back changes the planned replacements
- **THEN** Ardent rejects the rename before replacing the source
- **WHEN** sync reads replacement text that differs from its stored hash
- **THEN** sync preserves the pending files and reports the invalid receipt

#### Scenario: An earlier receipt has only path rewrites

- **WHEN** a schema 1 receipt without a `heading` mapping identifies the affected files by revision
- **THEN** sync uses its recorded path changes and hashes to finish the interrupted reorder

### Requirement: Record a view removal before moving the original

Before capturing a view for removal, Ardent SHALL flush a private schema 1 record at
`.ardent/.workspace-moves/view-removal.yaml`. The record SHALL bind the original and private paths to the identities of
the file and both directories with a checksum. Ardent SHALL mark verification in the private directory before unlinking
the original. It SHALL retain the record until it has flushed the removal or restoration, or confirmed that capture
never moved the file.

#### Scenario: The original is missing

- **WHEN** both paths are empty and Ardent has no verification marker
- **THEN** sync reports the incomplete removal and keeps the record
- **WHEN** the verified removal completed before an interruption
- **THEN** sync flushes the affected directories and clears the record

#### Scenario: An editor replaces the file before capture

- **WHEN** the private directory is empty and the original path holds the editor's replacement
- **THEN** Ardent clears the unused capture record and leaves the replacement in place
- **AND** the pending move still checks the current view before removing it

#### Scenario: The recorded location changed

- **WHEN** the record fails its checksum or a directory or captured file has a different identity
- **THEN** sync leaves the files and record in place and reports the conflict
