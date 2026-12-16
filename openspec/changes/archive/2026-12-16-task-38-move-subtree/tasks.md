# TASK-38 implementation

Run `just check-fast` after code or input changes, including review fixes. Keep the full gate for finalization.

## 1. Actions and permissions

- [x] 1.1 Model destination parents separately from sibling placements in `ardent-core`. Test argument parsing, typed
      discovery and rejection of ambiguous or missing destinations.
- [x] 1.2 Resolve inherited receipt declarations and source restrictions. Test file roots, transitive tags, create-only
      parents, revoked grants and unchanged sibling permissions.
- [x] 1.3 Document the grant and command distinction in the guest guide. Check inspector output against the declared
      owners and ensure a command reference cannot authorize an edit.

## 2. Format support and structural moves

- [x] 2.1 Add optional move capabilities to the component interface and package validation. Test older packages,
      incompatible formats, malformed extents and unsupported selections.
- [x] 2.2 Prepare Markdown section transfers in the guest. Test same-file and cross-file moves, nested headings, front
      matter, boundary separators and accidental changes of parent.
- [x] 2.3 Implement shared parent discovery on the projected project in `ardent-cli`. Test the current parent, tracked
      file roots, stale or untracked choices, cycles and direct requests.
- [x] 2.4 Document the structural contract and rebuild the Markdown package per `guests/README.md`. Verify the installed
      component can preview a move without a language server.

## 3. Workspace review and recovery

- [x] 3.1 Verify relocation separately from Rename. Test insertion before removal in one file, a cross-file result, a
      forged result path and an unrelated replacement.
- [x] 3.2 Bind the full edit and path mapping to the approval. Test rejection before writing after grant, input,
      destination or authored data changes.
- [x] 3.3 Extend authored data transfer and sync. Test identical siblings, descendant tags, saved restrictions,
      references in other views and configuration, and backlinks after reopening.
- [x] 3.4 Retain progress through source and view publication. Interrupt after each boundary, clear the cache and verify
      one recovery, repeat sync, conflict retention and no replay after refresh failure.
- [x] 3.5 Document recovery in the README. Check the reported paths and recovery commands against interrupted Move and
      existing Rename fixtures.

## 4. Shared semantic command

- [x] 4.1 Declare `>lsp.move`, the provider command and separate workspace action. Test offline catalog inheritance,
      destination typing, grants and provider-specific capabilities.
- [x] 4.2 Expose bounded semantic queries through the host. Test document versions, positions, cancellation, disabled
      servers, missing capabilities and rejection of arbitrary server commands.
- [x] 4.3 Exercise a second provider with different access rules. Verify it can reject an inaccessible dependency
      through the same review path. Document the provider contract in the guest guide.

## 5. Rust relocation

- [x] 5.1 Resolve crate and module ownership. Cover all six supported declarations, inline and file-backed destinations,
      attached syntax, excluded kinds and cross-crate rejection.
- [x] 5.2 Resolve incoming and outgoing uses in the original snapshot. Test a third-file caller, imports, relative
      paths, name collisions, same-named functions and trait methods.
- [x] 5.3 Prepare path and visibility edits. Test narrow scopes, inaccessible ancestors, private helpers, field grants,
      retained inherent and trait implementations and public path warnings.
- [x] 5.4 Verify projected bindings and independently check the write scope. Test missing repairs, captured names, new
      callers, unresolved uses and denied files. Confirm no writes on failure.
- [x] 5.5 Document Rust limits and rebuild release packages per the guest guide. Exercise the installed Rust provider
      with rust-analyzer and confirm unavailable servers preserve sibling shortcuts.

## 6. Outline and hosted agent

- [x] 6.1 Connect the destination picker and review to the command menu and action list. Test cancellation, late
      replies, visibility reasons, warnings and selection in the destination file.
- [x] 6.2 Bind hosted plans to projected moves. Test an earlier step adding a caller, a later step using the result and
      rejection of a substituted destination or stale revision.
- [x] 6.3 Add README examples for both interfaces. Compare the preview, approved replacements and resulting node path
      for the same Rust move in browser and agent tests.

## Rust semantic engine

- [x] 6.4 Bundle a worker with Ardent. Start it on demand, reuse it across Rust moves and stop it on cancellation or
      retirement. Keep the executable choice outside project and plugin control.
- [x] 6.5 Check both snapshots with rust-analyzer libraries. Verify caller identity, dependencies and access, including
      implicit fields. Block incomplete checks and retain independent LSP, grant and recovery checks.
- [x] 6.6 Test the worker against compiler fixtures and live moves. Document its trust boundary, availability and
      limits.

- [x] 6.7 Check consumer coverage before comparing bindings. Test conditional modules, missing files and local
      development dependencies.
- [x] 6.8 Bind approval and recovery to the reviewed semantic evidence. Test changes that leave the edits unchanged.
- [x] 6.9 Group reference processing by file, compare sets and honor cancellation during repairs and projection.

- [x] 6.10 Separate ordinary and test targets and their evidence. Cover development cycles and local Cargo patches.
- [x] 6.11 Scope coverage checks to affected sources and keep unrelated module overrides out of move eligibility.
- [x] 6.12 Check the reported failures and controls in the browser, measure workspace coverage and update the contract.

## 7. Integration and final verification

- [x] 7.1 Run the native guest and packaging tests from `guests/README.md` at finalization. Verify the real-server move
      test ran and record any skipped checks.
- [x] 7.2 Format changed Markdown with `just fmt-md` excluding snapshot inputs, read TASK-38 through Backlog and run
      `openspec validate --all --strict`. Review the final diff against the task.
- [x] 7.3 Record the maintainer’s passing `just check` after the last fix, or the delegated result. Leave verification
      unchecked until that run passes.

The delegated `RUST_TEST_THREADS=2 just check` passed on 2026-12-16 after the final test assertion fix. Formatting,
Clippy, 1,429 Rust tests, the workspace build and 11 recipe tests passed.

## Workflow follow-up

- Archive the change in the implementation PR and verify the resulting specifications.
- Confirm the acceptance criteria and record the final summary in TASK-38 through Backlog.
