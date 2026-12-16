## ADDED Requirements

### Requirement: Declare and resolve semantic Move

A plugin’s semantic Move command SHALL inherit `>lsp.move` with a required destination node path. Ardent SHALL expose
the stable command ID and argument offline, check the plugin action grant and required server capabilities separately,
and resolve the selected declaration, its uses and dependencies against the reviewed workspace. Language rules SHALL
come from the provider.

#### Scenario: Inspect Rust Move offline

- **WHEN** a reader inspects `>rust.move` in Commands with the Rust server disabled
- **THEN** the reader sees `>lsp.move` and the required `destination` argument
- **AND** semantic Move is unavailable with a reason, while an eligible sibling reorder still works

#### Scenario: Distinguish a server suggestion from permission

- **WHEN** a server advertises a refactoring named Move but the selected node lacks the plugin’s workspace action grant
- **THEN** inspection executes no server command and a direct request cannot prepare the move

#### Scenario: Fail to establish the required bindings

- **WHEN** a server supports Rename but lacks information required to verify Move or stops during preparation
- **THEN** the caller sees why Move cannot proceed and no structural fallback writes the source

### Requirement: Run the Rust verifier independently of the language server

Ardent SHALL start the bundled worker on demand for Rust Move and check both reviewed snapshots before accepting a move.
The worker SHALL use only the supplied project documents and SHALL have no authority to edit files. Ardent SHALL retain
the language server and action grant checks. It SHALL NOT require a compiler invocation for preview.

#### Scenario: Repeat a review

- **WHEN** a reader reviews another Rust move in the same live session
- **THEN** Ardent can reuse the worker and supplies the current documents for both snapshots
- **AND** a change in file membership or resolver inputs invalidates the previous graph

#### Scenario: Lose the worker during verification

- **WHEN** verification is cancelled, times out, loses the worker or the language server session retires
- **THEN** Ardent discards the worker and makes no further writes for that failed check
- **AND** a new review can start a fresh worker without weakening verification

### Requirement: Establish coverage before accepting Rust bindings

The verifier SHALL distinguish verified moves, conflicts and incomplete evidence. Only a verified move may proceed. It
SHALL check coverage of the declaring target and affected local consumers in both snapshots. It SHALL compare ordinary
builds and test builds separately and bind approval to the evidence from both.

#### Scenario: Only the ordinary build loses a caller

- **GIVEN** a test-only module shadows a call to the moved declaration
- **WHEN** the proposed move leaves the ordinary call pointing at the old location
- **THEN** the worker reports the lost caller and Ardent makes no edits

#### Scenario: An incomplete graph returns matching results

- **WHEN** a missing module, unresolved condition or local dependency could hide an affected binding
- **THEN** the worker reports incomplete evidence even if it finds the same references before and after the move
- **AND** Ardent blocks approval and recovery before the next write
