---
id: TASK-55
title: Move Rust trait members with their implementations
status: Done
assignee:
  - '@codex'
created_date: '2026-12-15 09:33'
updated_date: '2026-12-17 11:25'
labels: []
dependencies:
  - TASK-38
references:
  - TASK-41
  - decision-12
  - openspec/changes/archive/2026-12-17-task-55-move-rust-trait-members
type: feature
ordinal: 55000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Moving a trait method, associated type or constant can leave implementations incomplete or change which member a use
resolves to. Extend Rust Move to keep the declaration, implementations and uses consistent when moving a member between
compatible traits in the same crate.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The outline and agent show eligible destination traits and identify every affected implementation.
- [x] #2 Move required members and matching implementations together. Preserve defaults and explicit overrides.
- [x] #3 Update trait imports and qualified uses while preserving references to unrelated members with the same name.
- [x] #4 Reject incomplete or ambiguous moves, including a missing target implementation or a conflicting member.
- [x] #5 Review the whole change together. A denied edit to any affected implementation leaves all files intact.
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
1. Match the selected trait member and all affected implementations in ordinary and test builds.
2. Verify the declaration, explicit definitions, defaults and caller repairs in one projected workspace.
3. Review and recheck all grants and bindings together. Preserve view entries and references through sync and recovery.
4. Follow the linked OpenSpec checklist for tests, documentation, packaging and final verification.

Apply decision-12 to the verifier. Replace handwritten prelude and size rules with rust-analyzer evidence. Compare new
errors against the original source and protect generic dispatch, hidden callers and source comments. Show the post-move
build and test reminder to both callers. Run the fast gate and recheck the change documents.

Fix the six review findings in order. Check existing view permissions, preserve generic calls, account for aliases in
conditional modules, merge duplicate import repairs, translate both ends of diagnostics and batch guest queries. Cover
each case with a regression test, rebuild the Rust package and run the review checks.

Fix the latest review findings in order. Separate implementing types from trait arguments, track actual view transfers,
merge module imports across builds and skip proven external implementations. Bound query work to the selected syntax and
batch transfer proposals by file pair. Replay the review fixtures and run the review checks.

Check inferred arguments of generic calls in moved code, then resolve public re-exports from the caller’s module. Skip
redundant import walks, reuse outlines for inherited defaults and batch caller repairs by file. Replay the five review
cases and run the review checks.

Compare all inferred helper arguments with stable enclosing parameter identities. Check dedicated imports after planning
qualified calls. Reject cycles of view transfers at preview. Reuse unchanged outlines and binding queries across
destinations, then replay each case and run the review checks.

Compare inferred arguments by declaration. Separate explicit trait paths from import uses. Repair dependencies in moved
declarations and overrides across modules. Exclude the selected member from inherited conflicts. Reuse selections during
discovery. Rebuild the guest, rerun the review examples and verify the final diff.

Reject unverified const arguments on helper calls. Distinguish concrete receiver types. Scope import checks to the
module that owns each import. Skip same-module dependency repairs and batch the rest. Rebuild the guest, rerun the
review examples and verify the updated change.

Compare the receiver of default method calls. Include lifetime slots when checking implementation overlap. Remove
obsolete private imports with review and permission checks. Limit binding evidence to affected uses. Replay the review
examples and run the review checks.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Move now pairs the declaration and explicit definitions in one review. Inherited defaults and new recipients contribute
to the approval even when their files stay unchanged. The native guest suite and three packaging tests passed. Rebuilt
the Rust package and checked the bundled guide against its source.

The final just check-fast passed outside the macOS sandbox, which blocked temporary files under /.vol. The live Rust
tests covered both callers, default recipients, generic parameter substitution, qualified uses, denied edits,
cancellation and recovery with multiple donors. Strict OpenSpec validation passed. The maintainer’s full just check and
the OpenSpec archive remain pending.

Review found invalid defaults, ambiguous imports, generic capture, stale recovery inputs and incomplete destination
choices. Recheck each projected destination, verify caller repairs against the guest and worker, share implementation
effects with both callers and test generic and local consumer cases.

Fixed the review findings. Discovery projects each viable move and shows the affected implementations in the picker and
agent. Move checks default obligations, unrelated method calls, generic capture and disjoint recipients. The guest
proposes each caller repair using the local dependency name. The host checks its range and projected binding. Recovery
reloads semantic inputs before resuming view writes.

The final just check-fast passed, including live tests for renamed dependencies, equivalent trait parameters and
interrupted recovery after changes to an excluded file or the Rust package. The guest tests, packaging tests and strict
OpenSpec validation passed. The full maintainer check remains pending.

Second review fixes cover function values, signature bounds, Self references and dedicated imports. Move checks caller
bodies and refuses uncertain macro or conditional uses. Recovery reconstructs the original tag assignments from approved
changes. The live test interrupts publication after receiving tags and notes change, then checks two syncs.

The final just check-fast passed with three test threads. The native guest suite, three packaging tests and strict
OpenSpec validation passed. A fresh package matched the bundled Rust files. The maintainer’s full check and archive
remain pending.

Decision-12 applies to Rust Move. Ardent checks the source changes, pairs implementations and preserves existing bounds,
other trait requirements and the bindings of affected uses. Missing evidence for those checks or a conflict they reveal
still blocks approval. A successful move does not guarantee compilation. The user or agent runs the build and tests
after the refactoring.

In the rust-analyzer experiment, a default method that lost `Copy` failed to compile without a diagnostic from
rust-analyzer. A call that switched from `Base<u8>` to `Base<u16>` compiled and returned a different value. That change
in dispatch remains a Move defect. Keep compiler checks in regression tests and avoid duplicating compiler rules in
Move.

Rust Move now compares the errors that the bundled rust-analyzer reports before and after projection. It matches each
tracked error by kind, build and translated source range. It checks the arguments of supertraits used through Self,
including const arguments. It refuses to erase comments in qualified paths and checks nested macros in generic callers.
The outline and hosted agent remind the caller to build and test after a trait member move.

Removed the handwritten rules for implicit size, copying and prelude trait implications. In the 100-pair experiment,
isolated worker inspection caught the changes in generic dispatch and accepted the pointer wrapper. It raised no flag
for 19 of the 40 compiler failures. The replay used the original and projected inputs without the language server or the
final comparison of mapped edits. These counts describe the fixtures, not the rate of failures in real projects.

The final just check-fast passed with one test thread after earlier timeouts in browser and language server tests. All
20 live Rust Move tests passed. They cover the build reminder in the outline and agent, a move that preserves a pointer
wrapper and compiles afterward, and rejection of changed caller bindings. The maintainer’s full check and archive remain
pending.

Move now checks each donor’s permissions against an existing receiving view. It compares generic trait arguments before
and after the move, follows trait aliases into conditional code and merges identical import repairs across builds. It
translates both ends of a diagnostic range so that a longer qualifier does not make an existing error look new.

The Rust guest parses the project once per batch of binding queries. For a declaration and 24 overrides with 2,000
unrelated functions, the packaged guest returned the same 25 groups as separate requests. Wasmtime fuel use for those
queries fell from 4.65 billion to 227 million units. Direct requests still report why the guest rejected a destination.

The final just check-fast passed with two test threads, including all 20 live Rust Move tests. The 219 guest tests and
three packaging tests passed. A fresh Rust package matched the bundled files. Strict OpenSpec validation passed. The
maintainer’s full check and archive remain pending.

Move now compares generic arguments on the implementing type separately from arguments on the trait. It derives view
transfers from the entries that actually move and merges imports by file, module and trait path across builds. An
unrelated qualified implementation from a known external crate no longer blocks a move. Unresolved local or unqualified
trait paths still block it.

The Rust guest limits syntax walks to the selected ranges and batches definition proposals by source and destination
file. With 2,000 unrelated functions and 123 overrides, the binding queries used 250 million of the 5 billion Wasmtime
fuel units available. The previous guest exhausted that budget. For 24 overrides, proposing the transfers used 184
million units in one call, down from 8.61 billion across 24 calls. These measurements cover the packaged guest alone.

In a three-file outline replay, the declaration and an override carried their notes to the correct files even though
another override moved in the opposite direction. A second replay kept the shared Engine import and added Control once.
The result compiled with unused imports denied in ordinary and test builds.

The Markdown picker test now waits for the note viewer to close before sending approval. Earlier runs timed out in
browser tests. The final just check-fast passed with one test thread, including all 47 browser tests and 20 live Rust
Move tests. All 221 guest tests and three packaging tests passed. The bundled Rust files matched the fresh package. The
maintainer’s full check and archive remain pending.

Move now checks inferred type arguments on generic calls inside moved members. In the outline, it withheld a move that
would switch `read(self)` from `Base<u8>` to `Base<u16>`. A move through a public re-export compiled and ran before and
after the edit.

The Rust plugin skips import lookup within a module, indexes private imports once per source module and batches caller
repairs by file. The 114-override fixture used 7% of the plugin budget after previously exhausting it. Batching cut fuel
use by 96% for 24 qualified calls in one file. Reusing outlines put the 48-default preview at 4.76 seconds, between the
two one-default runs at 4.98 and 4.54 seconds.

The final `just check-fast` passed, including 47 browser tests and 20 live Rust Move tests. All 222 guest tests and
three packaging tests passed. The bundled Rust package matched the fresh build. The maintainer’s full check and archive
remain pending.

Move now compares the type arguments inferred for a helper and its enclosing trait or impl. The picker withheld a move
that switched `Reader::read(self)` from `Reader<u8>` to `Reader<u16>`. Both versions compiled and returned different
values. Renaming `T` inside `Wrapper<T>` worked. Mixed method and qualified calls kept the old import only when a bound
needed it. Both examples compiled with unused imports denied and returned the same values before and after the edit. A
cycle of note transfers stopped at preview and left the sources and notes unchanged.

Destination discovery reuses original outlines and batches guest queries while verifying each projection separately.
With 500 unrelated functions, discovery for 16 destinations took 14.37 seconds, down from 23.58 seconds in the review.
The one-destination runs took 7.53 and 8.18 seconds. The picker also showed the correct default recipient for a 17th
destination.

`just check-fast` passed, including 47 browser tests and 20 live Rust Move tests. The bundled Rust plugin matched the
previous build. The maintainer’s full check and archive remain pending.

Move now distinguishes identically named types in different modules and accepts different paths to the same type. The
picker refused the move that changed helper dispatch. Five accepted examples compiled with unused imports denied and
returned the same values before and after the edit. They covered two paths to one type, a fully qualified caller, a
default, an override and an inherited declaration.

A default and an override that both needed a private helper in another module received qualified calls and one
visibility edit. The picker withheld that move when widening access would add the helper to a glob import.

The picker reuses file selections for overrides within each snapshot. With 16 destinations and 500 unrelated functions,
the override case took 11.76, 15.51 and 11.93 seconds, compared with 15.82 seconds in the review. The default case took
14.74, 7.70 and 10.95 seconds. These timings include language server startup and varied with system load.

`just check-fast` passed, including 47 browser tests and 20 live Rust Move tests. All 223 guest tests and three
packaging tests passed. The bundled Rust plugin matched the fresh build. The maintainer’s full check and archive remain
pending.

The picker now refuses a move that changed a helper’s inferred const argument from 1 to 2. Both versions compiled and
returned different values. Move uses rust-analyzer to check whether receiver types can overlap. In the terminal, five
moves with distinct receiver types and one with independent imports in nested modules compiled with unused imports
denied and preserved their results.

The Rust plugin skips dependency repairs within a module and batches the rest per destination. With 16 destinations, 16
overrides that called a helper and 500 unrelated functions, the Move command appeared in 23.86 seconds including
language server startup.

All 224 guest tests and three packaging tests passed. The bundled plugin matched the fresh build. After a language
server timeout, `just check-fast` passed on rerun with the original timeout, including all 20 live Rust Move tests and
47 browser tests. The maintainer’s full check and archive remain pending.

Move now checks the receiver of default calls, counts lifetime slots when pairing implementations and removes obsolete
private imports in review. It checks other member names only where imports can change lookup. The worker accepted 16,385
unrelated calls and enforced the 16,384 limit on calls to the moved method. In six CLI replays, two unsafe moves left
the source intact and four moves compiled with unused imports denied and preserved their results. `just check-fast`
passed, including 76 worker tests and 20 live Rust Move tests. All 224 guest tests and three packaging tests passed.
Rebuilt the Rust plugin. The maintainer’s full check and archive remain pending.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Rust Move transfers a trait method, associated type or constant together with its explicit definitions and caller
repairs. The outline and agent show which implementations change, including additional recipients of a default. One
approval covers the move. Bounds and supertraits stay unchanged. Users and agents still need to build and test the
result.

The maintainer delegated the full `just check` run on 2026-12-17. It passed on macOS after the final test fixes at
`41762d04`, including formatting, Clippy, 1,561 workspace tests (20 live Rust Move tests), the build and 11 recipe
tests. The workspace reported 29 ignored tests. The guest suite passed 226 tests and the packager passed three. The
bundled Rust plugin matched the fresh build.

Synced the Rust format, format component and source action specs. All 14 OpenSpec tasks are complete. Strict validation
passed before and after archiving.
<!-- SECTION:FINAL_SUMMARY:END -->
