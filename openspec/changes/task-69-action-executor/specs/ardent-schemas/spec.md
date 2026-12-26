## ADDED Requirements

### Requirement: Preserve the checked heading replacements

Before saving a heading rename that affects other files, Ardent SHALL flush a private schema 1
`.ardent/.pending-reorder.yaml` receipt. Its `heading` mapping SHALL record each file's original hash or absence and its
final text and hash or removal. For moves it SHALL include the destinations and any intermediate text and hash. Ardent
SHALL continue to read earlier receipts.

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
