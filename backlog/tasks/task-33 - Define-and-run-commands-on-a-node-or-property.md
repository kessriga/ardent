---
id: TASK-33
title: Define and run commands on a node or property
status: Done
assignee:
  - '@codex'
created_date: '2026-11-30 23:27'
updated_date: '2026-12-13 19:47'
labels: []
dependencies:
  - TASK-53
references:
  - TASK-31
  - TASK-32
  - TASK-52
  - AOM.md
  - openspec/changes/archive/2026-12-13-task-33-command-interface
type: feature
ordinal: 33000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Let a caller discover and run commands on a selected node or property. Use the same interface for structural creation,
semantic rename and moving a date by one day. Keep the action permissions from TASK-31.

The datetime plugin declares both commands on its property prototype. Each computes a new value with the existing pure
function and submits an ordinary property edit. Only a valid, populated, writable date qualifies. A read-only date
remains available to formulas.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A caller can discover applicable commands for a selected node and for a specific property on it.
- [x] #2 A caller can invoke a permitted node action. Source edits follow the action permissions from TASK-31.
- [x] #3 Examples specify the result, any write, and the behavior for an inapplicable or read-only target.
- [x] #4 Run next date or previous date on the selected DateTime property through the command interface.
- [x] #5 Plugin commands use Wasmtime async from the outset. Waiting for input or approval needs no dedicated thread.
- [x] #6 A test plugin resumes in place after a prompt. The terminal stays responsive during the wait.

- [x] #7 Cancellation discards the preview. Approval rechecks grants and revisions and applies only the reviewed edit.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Changed Markdown is formatted with rumdl
- [x] #2 README and specs match the new behavior
- [x] #3 OpenSpec change archived in the same PR when the task has one
- [x] #4 For code or input changes, record the maintainer’s passing just check after the last fix.
- [x] #5 For prose or planning changes alone, the documentation checks pass.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Define how Ardent and plugins declare commands that inherit from `#command`. Share target discovery, arguments and
   results across the callers in TASK-34 and TASK-35.
2. Use asynchronous Wasmtime host calls for plugin commands. Let authors write sequential code for prompts, results,
   confirmations and edit reviews. Release project locks before waiting for a response.
3. Exercise the interface with semantic rename, a permitted structural action and both DateTime commands. Cover
   cancellation, stale targets and denied writes.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Ardent and plugins supply command entities and their code. Use `>` for commands and `⁘root.commands` for membership. The
datetime provider can declare commands on `#datetime.date-property` once TASK-53 lands.

Plugin commands must start with async execution. They do not depend on TASK-52. Ardent owns the interaction and approval
of the exact proposed edit. Use `Formula` for pure CEL. An action’s `call` has type `Operation` and contains a single
effectful function call with arguments. Only executing the action invokes it. The function may return no value.

Offer Next date and Previous date only for a populated, valid, writable DateTime property. Each command writes the
result through the permitted property edit. If the target becomes read-only, reject the command without writing. The
pure CEL functions remain available for read-only values.

With TASK-53 merged, declare >datetime.nextDate and >datetime.previousDate once on #datetime.date-property. Both reuse
the normal property edit. There are no separate date actions. Keep command identity distinct from action identity
so >rust.rename can coordinate @rust.rename without changing existing grants.

Implemented the command interface and the configurable > shortcut for a selected property. Terminal tests cover resize
and concurrent sync during a WebAssembly prompt. Tests also cover cancellation, replacement of an approved candidate,
withdrawn grants and stale values. The datetime commands save through the existing project and view writers.

RUST_TEST_THREADS=4 just check-fast passed with a clean user configuration. A prior parallel run timed out while
preparing a live Rust rename. The native guest workspace and both package tests passed. Built the changed datetime and
CEL components directly for wasm32-wasip2 because the local WASI SDK lacks stdbool.h. The maintainer’s final just check
and archival remain pending.

Fixed the review findings. Create and Rename check inherited membership on the selected node. Discovery rejects offers
for another node or revision. The Inspector and action host resolve the same operation. A negative confirmation resumes
the guest. Declining an edit review cancels it. Packaging now supports interactive providers.

After the fixes, RUST_TEST_THREADS=4 just check-fast passed with a clean user configuration. All 186 native guest tests,
three packaging tests and 19 OpenSpec checks passed. The final just check remains with the maintainer.

After the second review, only a plain y accepts a property command confirmation or edit review. Date commands recheck
inherited values and write local overrides. Formula values reject malformed CEL and registered effects. Resolved node
commands revalidate requests before preview and approval. The Inspector reads command arguments from their own
declaration. The optional command export accepts typed arguments and leaves existing value providers usable.

RUST_TEST_THREADS=4 just check-fast passed with a clean user configuration after correcting the rename fixture to
declare its command on rust.fn. The run passed 846 Rust tests and one recipe test, with seven tests marked ignored. All
186 native guest tests, three packaging tests and 19 OpenSpec checks passed. Sync accepted the datetime component from
main. The final just check and archival remain pending.

Reproduced the install failure with pre-TASK-53 markdown-task and Rust manifests. Refresh now checks the installed
package identity and component path before replacing it. The staged package still has to pass full validation. Added a
regression to just check-fast. It passed with 847 Rust tests and one recipe test. Verified just install in isolation and
in the user account, compared all five installed packages with the release and synced the examples using the user
packages.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Ardent and plugins can offer commands for the selected node or property. Creation and semantic rename use the existing
action grants and approval checks. The datetime plugin changes only populated, writable dates. Plugin commands can wait
for interaction without blocking the terminal. The installer can refresh bundled plugins that use the old declaration
syntax.

The delegated final `RUST_TEST_THREADS=2 just check` passed after the last fix. Formatting, Clippy and the build passed,
along with 1,269 Rust tests and all 11 recipe tests. Seven Rust tests are subprocess entry points. A plugin refresh
subprocess failed without diagnostics in one four-thread run and passed on rerun.

`just check-fast`, all 186 native guest tests and three packaging tests passed. Rebuilt the release plugins and embedded
evaluator with WASI SDK 34 and verified the packaged files.

Synced the four specifications and archived the command interface. Markdown formatting and all 19 strict OpenSpec checks
passed.
<!-- SECTION:FINAL_SUMMARY:END -->
