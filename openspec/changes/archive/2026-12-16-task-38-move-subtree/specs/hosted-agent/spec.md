## ADDED Requirements

### Requirement: Review an agent move against the projected project

A hosted agent SHALL discover the same eligible parents as the outline and submit the selected subtree, action ID,
revision and destination node path. Review SHALL show the same repairs, warnings and visibility reasons for the same
inputs. Approval SHALL bind the exact destination and all affected edits. Later steps SHALL use the moved node’s
projected path and revision.

#### Scenario: An earlier step creates another use

- **WHEN** a preceding step adds a caller of the declaration being moved
- **THEN** the move preview includes that caller at its projected location before the plan writes anything
- **AND** if the provider cannot verify that projection, Ardent reports the blocked step before approval

#### Scenario: Use the result of a move

- **WHEN** a reader approves a plan that moves a node to another file and edits a property of the result
- **THEN** the later step edits the moved node even if another node now occupies its old path
- **AND** the host stops if the actual result differs from the reviewed path or revision

#### Scenario: Substitute a different destination

- **WHEN** the submitted destination differs from the parent in the approved plan
- **THEN** Ardent rejects the substitution and requires a new review before writing
