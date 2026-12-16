# TASK-38 · Move a subtree to another parent

## Why

Ardent can reorder siblings, but moving a node to another parent still requires manual edits that can strand its view
entries. Moving a Rust function can also break its callers and cut it off from the helpers it uses.

## What Changes

- Let readers and hosted agents choose an eligible parent by node path in the same project, including a tracked file
  root. Check the source’s move grant and the destination’s permission to receive that type. Keep sibling placement and
  its shortcuts unchanged.
- Let format plugins offer structural moves, semantic moves or both. Markdown can move a section without a language
  server. For semantic moves, share the Language Server Protocol (LSP) connection and review workflow. Each plugin
  decides which destinations are valid and how to repair the code.
- Introduce `>rust.move` based on `>lsp.move`. Move a module-level free function, struct, enum, constant, static or type
  alias within a crate. Move only that declaration and its descendants. Repair uses, imports and paths in both
  directions. Existing `impl` blocks and dependencies stay where they are.
- Bundle a Rust worker that checks both versions against a separate rust-analyzer index. Keep the language server
  checks. Run compiler comparisons in tests only.
- Show the smallest necessary visibility increases and why each is needed. Widening a field or dependency requires its
  own grant. Warn about public paths used outside the project. Reject an unsafe or incomplete move before writing.
- Review every affected file together. Recover interrupted writes and keep view entries, tags, references and backlinks
  with their nodes. Return the new node path even when another node takes the old one.

This updates decision-12’s Rust example. Moving `reset` from `engine` to `control` now updates resolved calls to
`engine::reset()` in the same edit. The original structural permissions still apply.

Out of scope are moving methods (TASK-54), trait members (TASK-55), modules (TASK-56) or declarations across crates
(TASK-57), generating compatibility re-exports, and implementing another language plugin.

## Capabilities

### New Capabilities

None. The change extends the existing source action and plugin contracts.

### Modified Capabilities

- `source-actions` defines destination discovery, validation and the approved scope of a move.
- `node-tags` separates receipt of an existing subtree from creation and visibility edits.
- `format-components` lets plugins declare move support and prepare bounded edits.
- `language-server-support` defines the shared semantic Move command and server availability.
- `markdown-format` preserves Markdown structure when the parent changes.
- `rust-format` defines eligible declarations, reference repairs, visibility and conflicts.
- `outline-browser` presents destinations, review and the new selection.
- `hosted-agent` binds a plan to the same destination, replacements and projected result.
- `ardent-layout` binds the approved move and its progress to the existing workspace recovery record.
- `sync` preserves authored data across files and separates a committed move from a failed refresh.

## Impact

The change spans core action and view types, the format component interface, the Markdown and Rust packages, the CLI
workspace host and the terminal browser. Existing packages keep scanning and offering their current actions. They opt in
to reparenting. No new server executable, project configuration or keyboard shortcut is required.
