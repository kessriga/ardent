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
