# language-server-support Specification

## Purpose

Let format plugins describe semantic commands that Ardent can inspect offline and prepare on demand through a language
server.

## Requirements

### Requirement: Resolve language servers from trusted defaults and User Settings

The interactive project browser SHALL start the bundled Rust server in the background by default when it loads the
verified Rust plugin. Only User Settings may disable the server or select a different executable. The host SHALL own the
connection, negotiate capabilities and preserve the scanner sandbox.

#### Scenario: Browse while the server starts

- **WHEN** the project browser loads a verified format plugin with an enabled language server
- **THEN** it starts initialization without waiting for a command
- **AND** navigation and the rename prompt remain available while the server initializes
- **AND** the first preview can use that connection when its inputs are current
- **AND** leaving the browser stops its language servers, including any still initializing

#### Scenario: Run a one-shot command

- **WHEN** a caller runs an ordinary sync or a structural action in a project that enables Rust
- **THEN** loading the format plugin for that operation does not start a background language server

#### Scenario: Use a plugin without a bundled default

- **WHEN** a project package advertises an executable and the host has no bundled default for that package
- **THEN** Ardent requires a user-selected executable before it can connect

#### Scenario: Rename with default settings

- **WHEN** a reader requests semantic rename in a Rust project with no User Settings file or no Rust server entry
- **THEN** Ardent uses the bundled executable name `rust-analyzer` to find the server

#### Scenario: Disable the Rust server

- **WHEN** the user sets `language-servers.rust.enabled` to `false` in User Settings
- **THEN** Ardent stops any active Rust server, keeps semantic rename unavailable and allows structural actions
- **AND** an executable override or a project setting cannot re-enable it

#### Scenario: Choose a compatible server

- **WHEN** the user selects a compatible executable in User Settings
- **THEN** Ardent connects to that executable even if the project nominates a different one
- **AND** if the executable is missing, exits, or lacks rename support, the reader sees why rename is unavailable and
  can continue using structural actions

### Requirement: Declare shared and plugin commands

The shared LSP commands, their properties and required tags SHALL have declarations in the `lsp` namespace. Each plugin
command SHALL have its own stable ID and inherit the corresponding shared declaration. Grants and saved command
references SHALL use that ID and its typed argument contract. A display title SHALL convey no permission.

#### Scenario: Inspect two commands with the same title

- **WHEN** two plugins declare Rename and inherit the same LSP rename declaration
- **THEN** the reader can distinguish the two plugin IDs and see the common owner of their inherited properties
- **AND** a grant for one ID does not authorize the other, even when their titles match

### Requirement: Discover refactorings for the current selection

When the connected server supports code actions, Ardent SHALL show the refactorings it offers for the selected document
range. Discovery SHALL be read-only. Reported titles, kinds and server command names SHALL NOT create callable Ardent
actions or change grants.

#### Scenario: Inspect different selections

- **WHEN** the server offers Extract function for one range and no refactorings for another
- **THEN** the interactive action picker shows Extract function only for the first range
- **AND** inspecting the offer executes no server command and changes no file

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
