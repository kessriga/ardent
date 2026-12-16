---
id: TASK-38
title: Define a shared Move command for language plugins and implement it for Rust
status: Done
assignee:
  - '@codex'
created_date: '2026-12-02 17:02'
updated_date: '2026-12-16 01:39'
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
  - openspec/changes/archive/2026-12-16-task-38-move-subtree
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
- [x] #35 The Rust semantic engine checks callers, dependencies and access before and after the move.
- [x] #36 Reject unverified moves. Test implicit private fields, silent rebinding and matching valid cases.
- [x] #37 Run compiler checks in regression tests. Interactive Move previews require no compilation.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [x] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Follow openspec/changes/archive/2026-12-16-task-38-move-subtree/tasks.md. Start with destination arguments and receipt
grants, then verify structural transfers and workspace recovery. Add the shared semantic contract, Rust repairs and both
caller workflows. Run just check-fast during implementation and follow the project gate at finalization.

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

Prototype a persistent rust-analyzer database outside the workspace. Compare projected moves with rustc on review
regressions and valid controls, measure cold and repeated checks and peak memory, and record the limits before deciding
on integration.

Use a persistent semantic engine for Rust Move. Resolve the original and projected workspace with rust-analyzer
libraries and verify caller identity, dependencies and access before approval and publication. Keep the shared workflow
independent of Rust. Compare with compiler results in regression tests, keeping compilation out of interactive previews.

Bundle the approved worker as a private mode of the Ardent executable. Keep one lazy analysis process per enabled Rust
connection, send reviewed source bytes and projected changes, and block on unavailable or inconsistent analysis. Test
subprocess reuse, failure and cancellation, semantic regressions and the live Move workflow. Preserve the existing
permission checks and the stock language server.

Address the worker review. Reproduce the compiler failures on the real Move path, reject incomplete module and
construction evidence, verify inferred consumers of relocated types, and support explicit workspace inheritance. Share
Cargo target discovery, name dependency and target roles, and report worker failures separately from server errors.
Repeat the reproductions with legal controls and run the fast, guest and documentation checks.

Revisit the Rust verification boundary. Check how the pinned rust-analyzer exposes resolved signatures, visibility,
field identity and inactive code. Limit checks for unverified consumers to places that lose access, preserve caller and
grant checks, and compare the reported cases against rustc. Match Cargo target paths, discovery and editions to Cargo
metadata. Make cancellation cover the whole verification and worker retirement. Run the guest, fast and documentation
checks and repeat the browser cases.

Finish the Rust verification boundary. Replace the guest’s spelling-based dependency type checks with resolved type and
callable checks in the bundled worker. Keep the existing private-type diagnostics, cover legal aliases and qualified
results, and verify preview and approval through the host.

Extend Rust Move verification to callers affected by wider visibility, ambiguous or stale glob imports, trait object
privacy and additional Cargo owners. Refactor the repair and evidence checks, keep discovery errors typed, clarify
verification modes and clean up imports. Add tests, replay the reviewed browser cases, rebuild the guest and run the
review checks.

Check projected Rust diagnostics for shadowing and lost import uses, connect tracked Cargo targets for glob verification
and handle inline target arrays. Separate traversal, repair and mapping responsibilities. Verify the review
reproductions and safe controls in the worker and browser, rebuild guests and run the review gate.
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

Rust Move prototype. Run `python3 spikes/task-38/measure.py` from the checkout. The isolated crate pins rust-analyzer
0.0.349 and its compatible Salsa version. It uses rust-analyzer’s test fixture loader, finds callers, qualifies paths,
checks a projected move in memory and restores the original files. The prototype reports access conflicts. It does not
change grants or widen visibility.

All 12 inputs compiled. The prototype caught five of six compile failures, including the private tuple constructor,
implicit private field, private dependency, private return type and binary entry point. Identifying the entry point also
needed the fixture target kind. The model missed a denied unused glob import. It accepted all five valid moves. The
remaining move compiled but called a different helper. Running it returned 2 instead of 1. Qualifying the original
dependency preserved 1.

On macOS arm64 with Rust 1.96, the 203-file synthetic crate had 10,000 unrelated functions. With one caller, the first
preview took 45 ms. Across 50 repeated previews the median was 3.6 ms and the 95th percentile was 4.0 ms. With 100
callers the same measurements were 83, 52 and 59 ms. The helper peaked at 32 and 53 MiB respectively. Incremental
`rustc --emit=metadata` took 276 and 295 ms at the median of five checks, alternating the move and undo. Compiler
timings include process startup. Preview timings include database setup on the first run and exclude process startup and
file export.

A persistent semantic model looks promising for previews. This experiment used generated modules without Cargo workspace
loading, macros, a standard library index or a second language server. It did not measure end-to-end Ardent latency.
Keep compiler checks for regression tests and measure a real workspace before deciding how to integrate the model.

Rust Move now starts the bundled worker through a private mode of the Ardent executable. The worker uses rust-analyzer
libraries (0.0.349, with Salsa 0.28.2 in Cargo.lock) for declaration identity, usage search and visibility on the
reviewed and projected documents. The Rust guest plans repairs. The host checks both sets of bindings, grants and
receipts. Other providers retain the shared Move workflow without the Rust engine. The worker has no command to edit a
file or run a build.

Measured the debug worker with a proposed MoveDirection relocation from actions/placement.rs to actions.rs in
ardent-core. Both requests covered 375 source files and manifests from the checkout. The pair sent 10.9 MB and returned
nine uses per snapshot. The first pair took 602 ms including startup. Ten repeats took a median of 93 ms including pipe
transfer and analysis. These measurements exclude host serialization, server queries and the rest of the preview.

Bundled worker verification. RUST_TEST_THREADS=2 just check-fast passed, including eight engine tests, three subprocess
tests, seven live Rust Move tests and 47 browser tests. The compiler fixtures reproduced E0451 for the private implicit
field and accepted both sides of the silent rebinding case. The engine blocked both bad moves and accepted the matching
controls. The live trait test caught an incorrect access check. The worker now uses trait visibility while retaining the
resolved implementation as the call target.

The rebuilt Rust guest passed the native workspace suite (206 tests) and all three packaging tests. Strict OpenSpec
validation passed all 20 items. The worker rejected oversized, truncated and malformed messages. This check covers the
local source graph. Missing external or generated definitions can block a move. The maintainer’s full just check and the
OpenSpec archive remain pending.

Worker review fixes. The host now chooses Rust sources and Cargo manifests from each reviewed snapshot independently of
the installed package’s filters. When a type or field has restricted visibility, the worker verifies module coverage,
inferred expression types and implicit field uses. If a missing module, unresolved construction or macro prevents
verification, the move stops before approval. An inferred consumer with insufficient access also blocks the move. The
worker does not invent a grant or widen access.

The guest and worker share Cargo target discovery in ardent-rust-project. They resolve explicit workspace paths against
the reviewed manifests. Named target kinds and dependency sites replace ambiguous flags and pairs. Cancellation and
timeout messages identify the worker.

Browser checks with rust-analyzer blocked all five unsafe review examples and left both source files intact. These
covered conditional compilation, a macro, an associated type alias, an inferred private return type and a Git-ignored
child module. With the child tracked, Ardent identified the inaccessible field in the child. Four controls applied and
compiled with rustc, covering an explicit workspace path, an accessible field, an accessible return type and an
unrelated tracked child.

Worker review verification. RUST_TEST_THREADS=2 just check-fast passed, including 11 engine tests, two shared Cargo
target tests, four worker process and error tests, eight live Rust Move tests and 47 browser tests. All 206 native guest
tests and three packaging tests passed after rebuilding the Rust package. All 20 strict OpenSpec checks passed. The
maintainer’s full just check and the OpenSpec archive remain pending.

The Rust worker now compares visibility scopes across the reviewed snapshots. It uses rust-analyzer to resolve function
signatures, nested types, field reads and patterns. A macro or conditional branch can still block a move in a module
that loses access. A sibling that never had access no longer blocks it for that reason. The guest proposes edits and the
host still checks permissions and bindings.

Shared Cargo discovery now resolves relative paths inside the project, honors target editions and Rust 2015 binary
discovery rules, and distinguishes manifest, ownership, path and edition errors. Retiring a session interrupts the
worker during verification. Cancellation or timeout also discards a cached worker between requests.

In 14 paired examples the worker agreed with rustc on nine rejected moves and five controls, including three checks of
parent visibility. In the browser, both spellings of the shared binary root prevented Move. Pausing the worker during
approval and disabling Rust stopped it within 1.1 seconds with both files unchanged. A debug worker smoke test on 378
documents with a synthetic private field took 562 ms cold and a median of 147 ms for five warm pairs. These timings
exclude the language server and browser.

Second worker review verification. RUST_TEST_THREADS=2 just check-fast passed, including 14 engine tests, five Cargo
discovery tests, four worker tests, eight live Rust Move tests and 47 browser tests. The native guest suite passed 206
tests. The rebuilt Rust package passed three packaging tests. Strict OpenSpec validation passed all 20 items. The
maintainer’s full just check and the OpenSpec archive remain pending.

The guest now proposes repairs for named dependencies without judging whether a type alias hides an inaccessible type.
The bundled worker checks resolved dependency types in both snapshots, including signatures, aliases, fields, constants
and statics. For a nameless argument such as &[], the worker can ask rust-analyzer for the expected parameter type. It
still blocks a move if it cannot resolve the type.

The worker matched rustc on 32 paired examples, with 18 rejections and 14 successful controls. Live browser checks moved
a caller whose helper returned a public type through a private alias, keeping the alias private. They also moved a call
with an empty slice of an accessible type. Both results compiled. Making either underlying type private blocked the move
and left the files unchanged.

Dependency type verification passed RUST_TEST_THREADS=2 just check-fast, including 17 Rust worker tests, eight live Rust
Move tests and 47 browser tests. The guest suite passed 206 tests and the rebuilt Rust package passed all three
packaging tests. Strict OpenSpec validation passed all 20 items. The maintainer’s full just check and the OpenSpec
archive remain pending.

The Rust engine now compares uses of every declaration whose visibility changes, including untouched method calls. It
checks trait objects in resolved types and blocks a glob that gains or loses a moved or widened declaration. It excludes
only the import names the host verified for removal. The guest and worker account for examples, integration tests,
benchmarks and build scripts when checking file ownership. The Rust engine owns the comparison rules. The host checks
grants, maps source ranges and manages the worker.

Browser checks blocked all seven reported cases plus two shared test and benchmark targets without writing. Four safe
variants moved and compiled, including the case where a helper needs wider visibility and the last private import
disappears. The worker agreed with rustc on 18 rejections and 14 successful controls. A synthetic move in a 381-document
snapshot took 497 ms cold and a median of 146 ms across five warm runs in a debug build. Those timings cover the two
worker requests only.

The extended verification passed RUST_TEST_THREADS=2 just check-fast, including 22 engine tests, six Cargo discovery
tests, eight live Rust Move tests and 47 browser tests. The guest suite passed 207 tests. All three packaging tests
passed with the rebuilt Rust plugin. Strict OpenSpec validation passed all 20 items. The maintainer’s full just check
and the OpenSpec archive remain pending.

Rust Move now reads both Cargo target array forms and follows local path dependencies, including renamed workspace
dependencies. It checks glob changes in tracked dependents. It compares local bindings against visible statics and
checks which module and trait imports lose their last use. Ardent blocks an unverified import change. The Rust guest now
walks nested imports iteratively. The host checks insertion ranges, node order and parent identity separately.

In the browser, nine unsafe cases stopped before writing. These included a shared binary entry point, a glob re-export
in a second workspace member, shadowed locals and imports that lost their last use. Three safe variants moved and
compiled. The Cargo manifests remained byte-identical in all 12 checks. The worker agreed with rustc on 32 additional
comparisons.

In a debug build with 383 documents, the median time for five warm pairs of worker requests was 264 ms for a private
struct and 514 ms for a public struct. The public case checks dependent targets. These timings exclude the language
server and browser.

The final review run of RUST_TEST_THREADS=2 just check-fast passed 1,032 Rust tests, including 25 worker engine tests,
eight Cargo discovery tests and eight live Rust Move tests. The guest suite passed 208 tests and the rebuilt packages
passed three packaging tests. Strict OpenSpec validation passed all 20 items. The full just check and the OpenSpec
archive remain pending.

Rust Move now checks coverage in both snapshots. The worker indexes unit tests and local development dependencies. It
reports incomplete evidence when a module, conditional source or local dependency cannot be checked. The host keeps a
digest of the semantic evidence in the private approval and compares it before publication and recovery. It groups
server locations by file, indexes edit offsets and checks cancellation during repairs and projection.

Browser checks blocked a feature-gated caller and a changed glob in a dependent unit test before any writes. A
controlled rust-analyzer session returned two references during preview and three during approval. Ardent rejected the
unchanged edit. Reordering the same references preserved approval. A move with 500 calls in one file updated all of them
and compiled.

The worker enables cfg(test) and does not enumerate feature or platform combinations. In an Ardent workspace fixture, a
Windows-only module in a dependent crate blocked a public move.

RUST_TEST_THREADS=2 just check-fast passed 1,040 Rust tests, including all nine live Rust Move tests and 47 browser
tests. The sandbox blocked a temporary file in a rename fixture, so the passing run used the same command outside the
sandbox. The rebuilt plugin passed all three packaging tests. Strict OpenSpec validation passed all 20 items. The
maintainer’s full just check and the OpenSpec archive remain pending.

The worker now keeps ordinary and test builds separate through approval. Test targets link to ordinary libraries, so a
development helper can depend on the library it tests. The worker follows possible local Cargo patches and checks
conditional branches for affected uses. An unrelated crate’s path override no longer hides destinations. The worker
still rejects shared ownership of edited files.

Browser checks blocked a lost ordinary caller, an import used only by tests after repair and a changed glob in a patched
consumer. Safe controls compiled, including the move with 500 callers. No move changed a manifest.

In a 384-file Ardent fixture, the worker returned complete evidence in both snapshots for seven of eight crate-private
probes and five of eight public probes, up from four and zero. The remaining probes reached an unresolved glob from
generated Wasmtime bindings in ardent-format. The worker still blocks those moves.

The final RUST_TEST_THREADS=2 just check-fast passed 1,046 Rust tests, including all nine live Rust Move tests and 47
browser tests. An earlier Markdown picker timeout did not recur. The guest suite passed 209 tests. The rebuilt Rust
plugin passed all three packaging tests. Strict OpenSpec validation passed all 20 items. The maintainer’s full just
check and the OpenSpec archive remain pending.

The host and guest now re-export the semantic Move types by name. All 16 probes in the 384-file workspace fixture
returned complete evidence in both snapshots, including the four previously blocked by the generated glob. Both guest
engine probes also passed. The verifier still blocks unresolved glob imports.

The final RUST_TEST_THREADS=2 just check-fast passed 1,046 Rust tests after a Markdown picker timeout on the first run.
All 209 guest tests and three packaging tests passed. Rebuilding with explicit exports produced the same release
packages and Move test binary as rebuilding with the wildcard.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Implemented a shared Move command for the outline and hosted agent. Markdown moves a subtree without a language server.
Rust moves a module-level declaration within one crate, updates callers and leaves helpers and implementation blocks in
place. The bundled worker checks ordinary and test builds separately. Approval and recovery require matching
permissions, revisions and semantic evidence.

The delegated `RUST_TEST_THREADS=2 just check` passed on 2026-12-16 after the last fix. Formatting, Clippy, 1,429 Rust
tests, the workspace build and all 11 recipe tests passed. The 18 ignored entries are subprocess entry points. All 75
browser tests and nine live Rust Move tests passed. The guest suite passed 209 tests and packaging passed three. All 16
workspace probes returned complete evidence in both snapshots.

Synced 17 requirements across 10 specs and archived the change. Strict OpenSpec validation passed all 19 remaining
items. TASK-54 through TASK-57 track methods, trait members, modules and cross-crate moves.
<!-- SECTION:FINAL_SUMMARY:END -->
