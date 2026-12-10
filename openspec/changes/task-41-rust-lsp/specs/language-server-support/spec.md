## Purpose

Let format plugins describe semantic commands that Ardent can inspect offline and prepare through a user-enabled
language server.

## ADDED Requirements

### Requirement: Opt in to a server in User Settings

Ardent SHALL use an external language server only when the user has enabled it. Only User Settings may override the
trusted package default with a compatible executable. Project configuration and project-supplied packages SHALL NOT
select the executable. The host SHALL own the connection, negotiate capabilities and preserve the scanner sandbox.

#### Scenario: Open a project without user opt-in

- **WHEN** a project enables Rust or includes a plugin advertising an executable, and the user has not enabled a server
- **THEN** opening the project starts no language server and ordinary Rust browsing and structural actions work

#### Scenario: Choose a compatible server

- **WHEN** the user enables Rust LSP and selects a compatible executable in User Settings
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
