# Design

## Context

Decision 8 puts scanning inside a WebAssembly component. Decision 12 gives Ardent ownership of project writes and
requires the outline and hosted agent to use the same grants. Rust already locates a method’s name through its syntax
tree in `guests/rust/src/properties.rs`. The current property setter edits that declaration. Its scope is too narrow for
a rename that also edits callers.

TASK-39 will supply the project snapshot, prepared workspace edit, review, apply and recovery contracts. The existing
agent plan in `ardent-cli` enumerates structural verbs. Semantic rename needs TASK-39’s stable action ID and typed
argument path for both callers.

## Goals / Non-Goals

Keep protocol handling in the project host. Keep language-specific names and grants in declarations. Reuse the existing
settings navigation, property inspector and source-action review. TASK-33 covers general command execution. This change
executes only semantic rename and leaves other server refactorings available for inspection.

## Decisions

### Resolve declarations through the existing tag model

Ship shared LSP declarations as plugin data. Define `lsp.rename` with an identifier target and one required string
argument, `new-name`. The Rust package declares `rust.rename` with type `lsp.rename`, which has type `system.action`. It
grants rename to named Rust declarations with an editable identifier. Use the existing type and transitive tags
resolution for action properties, restrictions and declaring owners. Group concrete commands by the supplying package
even when several packages share a namespace. A second catalog in Rust code would lose the declaration owner and let the
offline inspector drift from the action contract.

Use `ardent-core` for generic declaration resolution, user settings data and action values. Keep the LSP method table
and Rust refactoring names out of core. In `ardent-format`, extend optional verified package metadata and read the
identifier byte range from the guest. Keep the extension optional for packages without LSP support.

### Keep the server process in the CLI

Add a project-scoped LSP client in `ardent-cli`. Start the bundled Rust server in the background when the interactive
project browser verifies the Rust plugin, including when User Settings omit its entry. An explicit `enabled: false`
disables the server even when an executable override exists. Read both settings from the user configuration before
merging ordinary project overrides. Resolve the Rust default from bundled package metadata. A project pin can describe
the scanner and its commands but cannot redirect process launch. Resolve the executable independently of the project
directory and launch it directly. Keep the server outside the scanner’s Wasmtime instance and leave scanning independent
of startup, handshake failure and disconnects. The first preview shares the startup connection when its inputs are
current. A Rust project nested in a larger Cargo workspace refreshes its index before the first reference search because
its watcher cannot see edits in sibling crates. An ignored source file or a directory Ardent skips can also hide a
caller. When the input scan is incomplete, the first reference search uses a fresh index without opening excluded paths
in Ardent. Approval still checks references using a fresh index. When a session can serve the first preview,
rust-analyzer primes its caches at startup. A session opened for a fresh check, or one that a nested project must
replace before the first preview, loads the workspace and computes queries on demand. Retire a server when its plugin or
executable changes or the user disables it. Reap startup workers and their processes when the browser closes. Ordinary
one-shot commands skip background startup.

On initialization, negotiate rename, optional prepare-rename, code actions and document position encoding. Track
document versions against the source bytes used for each request. Convert the guest’s identifier byte range to a
protocol position using the negotiated encoding (UTF-16 by default). A node’s full span can start on documentation or an
attribute. Sending that position can select a different symbol or yield no result. Close the connection with its project
session and invalidate outstanding requests when their snapshot no longer matches.

### Adapt rename to the workspace edit contract

Both callers target the same node path and action revision. Resolve its effective grant and Rust’s identifier range,
validate the typed argument, and ask the server to prepare the rename when supported. Request the workspace edit with
`textDocument/rename`. Convert both plain and versioned LSP text edits against the matching TASK-39 snapshot, including
files that were closed when the request began. Reject unmappable ranges, conflicting edits, unsupported file operations
and paths outside the write policy before offering approval. A null or empty result has nothing to apply.

Use the selected declaration’s grant for all reviewed references to that symbol. Ardent uses the user-selected server
for semantic resolution and shows the actual replacements. A spelling search would also match unrelated methods. Bind
approval to the exact prepared edit. On apply, TASK-39 rechecks every affected revision and permission, publishes the
approved edits, syncs and reports any interruption. Never repeat the LSP request to regenerate an approved edit. For a
chained action, use the projected source supplied by TASK-39 or report that the request cannot be prepared on that
snapshot. A server-initiated write request cannot bypass host review.

### Review module moves and Rust record shorthand

When resolving a Rust module, ask the server for its definition. A file-backed module can authorize renaming its source
file, its companion directory or its directory containing `mod.rs`. Match the proposed source and destination to the
module definition and the requested name. Check all affected paths against the project write policy and reject an
occupied destination. Retain the moves with the approved edit and record publication progress so recovery can recognize
a completed move. Capture each source in an owner-only directory under `.ardent/.workspace-moves/` and verify its
identity and contents before installing it at the approved destination. Sync can recover a captured source after cache
cleanup. Resolve original references before resuming the pending changes.

Rust record syntax sometimes requires adding or removing a field name and colon. The Rust component identifies the
editable bytes at each shorthand reference. The host verifies the server's replacements against those independently
derived ranges and the requested new name.

### Give browsing and execution separate entry points

In `ardent-tui`, reuse the settings outline’s provider grouping, selection restoration and property viewer. Commands
renders declaration rows with server availability, without opening a writable settings document. Wire configurable
defaults for `C` in the explorer and outline and `r` in the source outline. Keep the editor’s existing replace-character
binding local to the editor. Open the new-name prompt locally. On submission, route the shortcut and hosted-agent
request through the CLI action host.

For contextual discovery, send `textDocument/codeAction` with the selected document range when supported. Display
returned refactorings in the action picker, respecting disabled reasons. A code action can include a server command or a
deferred edit. Listing it triggers neither. Saved commands can refer to the plugin’s stable ID and argument contract.

## Risks / Trade-offs

- A server can lack a feature or disappear mid-request. Discard its pending result, explain the unavailable action and
  keep structural actions usable.
- Document versions may be absent from an LSP reply. TASK-39’s project revisions must still bind every edit to the
  source used for preparation. Reject the result when Ardent cannot establish that correspondence.
- Multi-file writes can be interrupted. TASK-39 owns recovery after writes start. Stale or unauthorized edits must fail
  before that point.

## Migration Plan

Install the updated Rust package through the existing package update path. Packages without semantic declarations and
projects without User Settings continue to scan. Disabling LSP returns Rust to structural actions only.

## References

The protocol defines symbol rename and range-based code action discovery separately.
[LSP rename](https://github.com/microsoft/language-server-protocol/blob/gh-pages/_specifications/lsp/3.17/language/rename.md)
and
[LSP code actions](https://github.com/microsoft/language-server-protocol/blob/gh-pages/_specifications/lsp/3.17/language/codeAction.md).
