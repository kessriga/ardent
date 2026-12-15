---
id: TASK-38
title: Define a shared Move command for language plugins and implement it for Rust
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-02 17:02'
updated_date: '2026-12-15 14:58'
labels: []
milestone: m-4
dependencies:
  - TASK-36
references:
  - decision-12
  - TASK-31
  - TASK-33
  - TASK-46
  - TASK-39
  - TASK-41
  - TASK-54
  - TASK-55
  - TASK-56
  - TASK-57
  - openspec/changes/task-38-move-subtree
type: feature
ordinal: 38000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Let a reader or hosted agent move a node and its descendants to an eligible parent in the same file or another tracked
project file. Each format plugin declares whether it supports structural moves, semantic moves or both. Ardent checks
permissions and handles review, publication, recovery and sync. TASK-46’s sibling moves keep their existing behavior.

Define a shared Move command for plugins that use the Language Server Protocol (LSP). Ardent manages the connection.
Each plugin applies its own language rules and proposes edits or reports conflicts. Rust is the first implementation.
Other language plugins can use the same workflow.

Rust Move covers module-level declarations within one crate. The Rust plugin resolves callers and dependencies before
the move, repairs paths and imports and proposes the smallest necessary visibility increases. Only the selected
declaration and its descendants move. Existing `impl` blocks and dependencies stay in place. Widening a field’s or
dependency’s visibility requires its own property edit grant. This replaces decision-12’s rule for Rust callers. Its
move and receipt grants still apply.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 `>rust.move` inherits `>lsp.move`. The outline and hosted agent use the same action and grants.
- [x] #2 A test plugin can apply different access rules through the same Move workflow without changing the host.
- [x] #3 Markdown can reparent a permitted subtree without a language server. Its structural move preserves other text.
- [x] #4 Rust Move accepts module-level free functions, structs, enums, constants, statics and type aliases.
- [x] #5 Allow Rust destinations in inline and file-backed modules of the same crate, including the crate root.
- [x] #6 Rust Move omits methods, trait members and modules as sources and rejects these and cross-crate moves.
- [x] #7 Warn when a public path change may break external callers. Do not add a compatibility `pub use` automatically.
- [x] #8 Both interfaces show the subtree and eligible parents, including the current parent and tracked file roots.
- [x] #9 Pass a destination node path. The source must grant move and the parent must accept the node type.
- [x] #10 The picker omits invalid parents. A direct move to a parent granting only create leaves all files intact.
- [x] #11 Reject moving a file root, moving into the selected subtree, or moving to an incompatible format.
- [x] #12 Both interfaces preserve descendants, docs and attributes when reordering or moving within or across files.
- [x] #13 Moving `reset` from `engine` to `control` updates `engine::reset()` to `control::reset()` in a third file.
- [x] #14 Update `use crate::engine::reset` so `reset()` calls the moved function. Leave `spare::reset()` intact.
- [x] #15 The moved Rust code still uses the same declarations, including methods that require a trait import.
- [x] #16 Rust checks the full module path and widens the moved item’s visibility only as far as its callers need.
- [x] #17 Keep dependencies in place. If a private helper needs wider access, propose the narrowest sufficient scope.
- [x] #18 Require the helper’s own visibility edit grant. A move grant alone cannot widen access to the helper.
- [x] #19 The preview shows each visibility change, its old and new scope and the use that requires it.
- [x] #20 Report the conflict and write nothing if a required change is illegal, denied or cannot be resolved safely.
- [x] #21 Rust edits cover only the subtree, boundary separators and required path, import and visibility changes.
- [x] #22 Both interfaces show every replacement before approval. Cancellation leaves all files intact.
- [x] #23 If the Rust server is unavailable, disable semantic Move and keep sibling reordering available.
- [x] #24 Recheck both selections, all grants, write policy, references, dependencies and revisions before writing.
- [x] #25 Rescan candidates and verify callers and dependencies still resolve to the intended declarations.
- [x] #26 A new caller or stale preview invalidates approval. Rejection leaves every file intact.
- [x] #27 Serialize writes. Record each file’s original and intended state durably before the first replacement.
- [x] #28 After interruption, finish a matching pending move before accepting actions or syncing any affected file.
- [x] #29 Recovery preserves external edits, names conflicting paths and retains the record for reconciliation.
- [x] #30 Sync refreshes every affected file and selects or returns the moved node’s new path.
- [x] #31 If sync fails after commit, report that the move landed. Retrying sync never repeats the edit.
- [x] #32 Moving a struct or enum leaves all inherent and trait `impl` blocks in place. Update their paths and imports.
- [x] #33 If `impl Engine` needs wider access to `Engine::state`, require the field’s own grant or reject the move.
- [x] #34 View entries, tags, references and backlinks follow the moved node and its descendants across files.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [ ] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Follow openspec/changes/task-38-move-subtree/tasks.md. Start with destination arguments and receipt grants, then verify
structural transfers and workspace recovery. Add the shared semantic contract, Rust repairs and both caller workflows.
Run just check-fast during implementation and follow the project gate at finalization.

Review fixes. Reproduce private-method and trait-import failures with compiler-backed tests. Bind access and import
repairs to their owners. Project authored state and destination revisions across hosted steps, share dispatch and expose
review notes. Verify the bundled plugins, both browser reproductions and the fast gate before updating PR 82.

Second review. Protect constant patterns, tuple fields and destination imports in Rust. Let providers identify import
ranges and access properties. Preserve source permissions and verify receiving views before donor writes. Project sync
changes and numbered references into subsequent steps. Consolidate review metadata and dispatch, update the plugin guide
and verify with live projects and just check-fast.

Third review. Verify source binding queries and scan consistency. Reject unsafe Rust field, signature, module and
identifier cases. Account for prior hosted edits and reject unsupported file projections. Recheck authored permissions
immediately before exchange and keep recovery evidence through cache loss. Add regressions, rebuild and verify the
review reproductions.

Fourth review. Recheck restrictions against approved outlines during publication and recovery. Project configuration
fingerprints. Clean up verified displaced files after recovery. Reject duplicate server locations. Separate Rename from
Move discovery and batch destination checks. Verify Rust attributes, implicit fields, dependency types and imports. Add
regressions, rebuild packages and retest the review examples.

Fifth review. Check binary entry points and implicit field and constructor access. Preserve Self references and guard
glob imports. Discover automatic binary targets. Recheck semantic eligibility and validate import removals
independently. Project tag views across files and try a blank separator for setext headings. Rebuild, test and repeat
the failing examples.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Move uses the shared workspace review and approval path. The Rust guest reads Cargo targets with the existing toml_edit
package so explicit library and binary paths use the same ownership checks as default targets. Markdown needs no
language server. The separate probe component rejects a private dependency without proposing any access change.

The guest workspace passed 196 tests and the packaging suite passed three. All five Move cases ran with rust-analyzer
1.96.0. Their isolated child tests run through parent tests. The browser and hosted plan produced the same Rust preview.
Markdown recovery tests covered interrupted source and view writes, cache loss, restored files, saved restrictions, and
references in views and project settings.

RUST_TEST_THREADS=2 just check-fast passed on the final implementation, including the 47 browser tests. Earlier runs
with four threads hit intermittent terminal timeouts. No timeout or assertion was relaxed. Strict OpenSpec validation
passed all 20 items. The maintainer’s full just check and the OpenSpec archive remain pending.

Review fixes. Rust Move now checks a private method’s own visibility grant. Trait imports stay inside the moved block,
and the host verifies that each import resolves to the owner of the method. The browser moved three test functions
successfully. All three projects compiled before and after the move, including a case with two imports at the same
offset.

Hosted previews show public path warnings and visibility reasons. The agent uses the shared action dispatch and carries
destination revisions, view entries, settings references and restrictions into later steps. Tests cover two consecutive
transfers, a restricted destination and a property edit on a move result without a separate destination read.

After the review fixes, RUST_TEST_THREADS=2 just check-fast passed with all six live Rust Move cases and 47 browser
tests. The 196 guest tests, three packaging tests and all 20 strict OpenSpec checks passed. The full maintainer gate and
archive remain pending.

Second review fixes. Rust Move preserves constant patterns and rejects a conflicting destination import or a change to
tuple field access. The provider supplies path and import syntax, import ranges and access properties. The host checks
the range, grant and resolved owner. The review carries warnings and visibility reasons for the whole move.

A transfer copies the source view’s permissions when it creates a file. It saves and rechecks the receiving view before
removing the original entry. Hosted plans account for refreshed parent fingerprints and references to numbered nodes in
other files.

After the second review, RUST_TEST_THREADS=2 just check-fast passed with seven live Rust Move cases and 47 browser
tests. All 199 guest tests, three packaging tests and 20 strict OpenSpec checks passed. In six temporary browser
projects, four moves compiled before and after, and two rejected moves left both files unchanged. The constant pattern
returned false in both versions. A CLI move preserved mode 0600. The maintainer’s full just check and the archive remain
pending.

Third review fixes. The host now requires a reference query for the selected declaration’s own name, reuses the original
outline and rechecks saved grants after language-server verification. Workspace publication keeps the active exchange in
the existing private move storage. It still reads earlier approvals that used the cache.

Hosted plans project saved note fingerprints after an ordinary source edit. Review rejects a transfer that cannot
account for changes to saved data or a prior file rename. Rust Move checks module conditions, compares normalized
identifiers and stops when it cannot verify field access or a helper’s return type.

Third review verification. RUST_TEST_THREADS=2 just check-fast passed, including 47 browser tests, seven live Rust Move
tests and recovery after cache loss. All 202 guest tests, three packaging tests and 20 strict OpenSpec checks passed.
The browser rejected five unsafe moves in compiling Rust projects. Revoking permission during verification left both
files unchanged. A hosted move kept the edited caller’s note, and a plan with a prior module rename stopped before
approval. The maintainer’s full just check and the archive remain pending.

Fourth review fixes. Publication and recovery resolve restrictions against the approved outlines, even when files
contain identical sections. Consecutive moves carry parent fingerprints into project configuration. Recovery removes
verified backups after recording progress and preserves a changed backup for inspection.

Move rejects duplicate language-server locations and checks candidate destinations in one batch. Rename skips Move
discovery. Rust checks attribute names, implicit field access and dependency types. It removes a simple private import
only when it can verify that the move leaves no other users. Semantic Move providers built against the earlier draft
need a rebuild.

Fourth review verification. RUST_TEST_THREADS=2 just check-fast passed, including 47 browser tests, seven live Rust Move
tests and recovery after cache loss. All 204 guest tests, three packaging tests and 20 strict OpenSpec checks passed.
Browser checks covered identical headings, consecutive moves and duplicate server replies. Three Rust examples compiled
before and after the move. Four unsafe moves stopped before approval and left the files unchanged. The maintainer’s full
just check and the archive remain pending.

Fifth review fixes. Direct Move requests now recheck provider eligibility. The host checks import syntax against the
installed command. Hosted plans use projected tag assignments across files. Markdown inserts a blank line when an
underlined heading would absorb a paragraph.

Rust recognizes both automatic binary layouts and keeps binary entry points at the crate root. It preserves Self in
implementations, checks private tuple constructors and fields needed by existing struct updates, and stops when it
cannot verify a glob import. The live Rust Move tests compile the result of each successful move. Preview still uses
language-server queries and plugin checks without running a project build.

Fifth review verification. RUST_TEST_THREADS=2 just check-fast passed with 47 browser tests and seven live Rust Move
tests. The Markdown creation picker timed out once during overlapping runs and passed on its own with the same timeout.
All 206 native guest tests, three packaging tests and 20 strict OpenSpec checks passed.

Browser checks confirmed that four Rust moves that would break compilation now leave both files unchanged. Five examples
compiled before and after the move, including both automatic binary layouts, Self and two import cases. A two-step
hosted plan kept a tag on its new parent. Markdown preview added a separator only when needed. The maintainer’s full
just check and the archive remain pending.
<!-- SECTION:NOTES:END -->
