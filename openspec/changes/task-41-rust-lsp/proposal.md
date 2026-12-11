# TASK-41 · Optional language server support for Rust

## Why

Renaming `Engine::reset` from the outline should update calls to that method across the project and preserve calls to
`Timer::reset`. The current Rust name edit changes a declaration. A language server can resolve which callers refer to
it.

## What Changes

- Let the Rust format plugin declare optional Language Server Protocol (LSP) support with `rust-analyzer` as its
  default. The project browser starts it in the background as soon as the Rust plugin loads. Users can disable it or
  select another compatible executable in User Settings. Structural actions work independently.
- Define shared LSP commands, properties and tags in the `lsp` namespace. A plugin command inherits its contract and
  supplies its own stable ID. A reader can inspect those declarations even when the server is offline.
- Open a read-only Commands outline with `C`. Group entries by plugin. Discover the server's refactorings for the
  selected range through the existing action picker.
- Bind `r` to an immediate new-name prompt for named Rust declarations. Both the outline and hosted agent submit the
  same typed action. The selected declaration’s grant covers the approved edits to resolved references and the module
  source moves shown in the preview.
- TASK-33 owns general command execution and composition. Extend TASK-39’s workspace edit preview, approval and recovery
  to cover LSP module moves.

## Capabilities

### New Capabilities

- `language-server-support` covers optional server connections, inherited command contracts and contextual discovery.

### Modified Capabilities

- `rust-format` declares the Rust server default, the rename command and its identifier target.
- `source-actions` defines the semantic rename grant and how both callers submit a rename for review.
- `outline-browser` defines the Commands outline and the temporary source-outline rename shortcut.
- `ardent-layout` defines durable, Git-ignored storage for sources captured during a move.

## Impact

The Rust package supplies declarations and identifier locations. The format host loads the package, the CLI owns the
server connection and passes proposed edits to TASK-39, and the terminal browser displays commands and requests a
rename. Existing packages and users without a configured server keep their current outline and structural edits.
