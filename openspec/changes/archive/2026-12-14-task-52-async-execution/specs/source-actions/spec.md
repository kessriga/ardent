# Spec Delta

## ADDED Requirements

### Requirement: Preserve the edit outcome across cancellation

Ardent SHALL report an edit as cancelled without changes only when it can establish that no part committed and no
pending approval can still publish it. Once publication starts, Ardent SHALL account for completed writes and preserve
the information needed to recover an interrupted edit. A committed edit followed by a failed sync SHALL remain committed
even if the caller requests cancellation.

#### Scenario: Cancel while waiting to edit

- **GIVEN** another session holds the project lock and an edit is still cancellable
- **WHEN** the caller cancels the queued edit and the other session releases the lock
- **THEN** the cancelled edit changes neither source nor authored views
- **AND** a later sync cannot publish that edit

#### Scenario: Two approved requests use the same revision

- **GIVEN** two callers reviewed different changes to the same source revision
- **WHEN** the first edit commits before the second can write
- **THEN** Ardent preserves the first edit and rejects the obsolete request
- **AND** the second caller must review a new candidate before publishing it

#### Scenario: Permission changes during a rename check

- **WHEN** a reader approves a rename and the grant is revoked while the language server verifies references
- **THEN** Ardent rejects the edit before replacing any file and preserves the intervening change

#### Scenario: Interrupt an edit after the first replacement

- **WHEN** an approved edit stops after the declaration reaches disk and before its caller changes
- **THEN** the outcome identifies the applied declaration and the outstanding caller
- **AND** sync checks the retained approval, permissions and revisions before completing any pending write
- **AND** repeated recovery leaves completed edits intact

#### Scenario: Cancel as sync fails after a write

- **WHEN** a source edit commits and the caller requests cancellation as its following sync fails
- **THEN** the result identifies the committed edit and the sync failure separately
- **AND** retrying sync leaves the edited source unchanged and never repeats the action
