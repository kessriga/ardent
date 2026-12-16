## ADDED Requirements

### Requirement: Offer structural and semantic relocation independently

A format plugin SHALL be able to offer structural moves, semantic moves or both for a selection. The plugin SHALL
identify the complete source extent, valid insertion boundary, required separators and any semantic repairs or
conflicts. The host SHALL validate the proposed edits and rescanned outlines before review. The plugin SHALL have no
direct write access.

#### Scenario: Load an older component

- **WHEN** a package supports scanning and sibling placement but supplies no relocation capability
- **THEN** the outline and sibling moves remain available and no change of parent is offered

#### Scenario: Use a second provider with different rules

- **WHEN** a test plugin permits a structural move for one type and requires semantic review for another
- **THEN** both callers see those distinctions through the shared workflow
- **AND** the plugin can reject an inaccessible dependency instead of proposing a visibility change, without any
  Rust-specific input

#### Scenario: Propose an invalid candidate

- **WHEN** a provider omits a descendant, changes an unrelated use, supplies an invalid range or returns a different
  parent
- **THEN** Ardent identifies the invalid candidate and offers no approval
- **AND** an edit that omits a required repair fails even when the remaining replacements are permitted

#### Scenario: Select a bundled verifier

- **WHEN** a Rust package declares `move-engine: rust` on its semantic Move command or omits that key
- **THEN** the host requires the bundled Rust verifier in either case
- **AND** it rejects that verifier on another package or command and accepts no worker path or arguments
