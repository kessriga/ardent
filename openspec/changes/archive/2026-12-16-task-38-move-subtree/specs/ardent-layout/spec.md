## ADDED Requirements

### Requirement: Retain the approved relocation through publication

Ardent SHALL serialize writes and durably bind the approved source, destination, original and intended file states, path
correspondence and affected authored data to the workspace approval before the first replacement. Recovery SHALL survive
loss of the derived cache. Ardent SHALL resolve a matching pending move before accepting further actions or syncing any
affected file. Conflicts SHALL preserve both the external changes and the pending record.

#### Scenario: Restart after publishing the destination

- **GIVEN** the destination has reached disk but removal and caller repairs are pending
- **WHEN** the approving user clears the cache and runs sync with matching inputs
- **THEN** Ardent recognizes the published destination, rechecks permission and resolution against the approved inputs
  and finishes only pending writes
- **AND** a second sync creates no duplicate declaration and repeats no source edit

#### Scenario: A caller changes during interruption

- **WHEN** recovery finds an external edit in a pending caller or an undo of a published replacement
- **THEN** Ardent names the conflicting path, reports completed and remaining writes and preserves the user's bytes
- **AND** `.ardent/.pending-workspace-edit.yaml` remains available for reconciliation and ordinary actions cannot
  proceed

#### Scenario: Lose the ability to verify a pending repair

- **WHEN** required server evidence is unavailable or a dependency loses its visibility grant during interruption
- **THEN** Ardent identifies the blocked check and retains the approval without applying further repairs
