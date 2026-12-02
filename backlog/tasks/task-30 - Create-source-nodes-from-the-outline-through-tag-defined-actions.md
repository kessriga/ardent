---
id: TASK-30
title: Create source nodes from the outline through tag-defined actions
status: Done
assignee:
  - '@codex'
created_date: '2026-11-30 22:22'
updated_date: '2026-12-02 15:19'
labels: []
dependencies:
  - TASK-28
references:
  - openspec/changes/archive/2026-12-02-task-30-create-source-nodes
  - openspec/changes/archive/2026-12-02-task-30-browser-startup
  - openspec/changes/archive/2026-12-02-task-30-module-functions-and-feedback
type: feature
ordinal: 30000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers need a way to make small edits to source files from the outline. A node’s tags determine which edits make sense
there. For example, a reader can select a Rust `impl` block and create a function inside it.

The action verbs identified so far are `create`, `move`, and `delete`. This task implements `create`. The parameters and
behavior of `move` and `delete` are future work.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A tag can declare a list of permitted actions. Each action consists of a verb and its parameters.
- [x] #2 The outline offers only actions declared by the selected node’s tags.
- [x] #3 `create` takes the child type first. Its format plugin defines and validates the remaining arguments.
- [x] #4 The inherent Rust `impl` type declares `create rust.fn`. The trait `impl` type does not offer it.
- [x] #5 `create rust.fn reset` inserts `fn reset() {}` in the selected inherent impl and preserves surrounding bytes.
- [x] #6 After sync, the new function appears as a `rust.fn` child of that same `impl` block.
- [x] #7 Requesting a `create` action that the node’s tags do not permit leaves the source unchanged.
- [x] #8 Callers can discover and run a complete create request without an interactive terminal.
- [x] #9 Create child opens an inline draft under the selected parent and selects the new child after sync.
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
1. Resolve tag permissions and discover the format plugin’s ordered creation arguments.
2. Refine the Rust impl types and prepare a named function insertion in the Rust plugin.
3. Validate and apply complete requests through the same host operation for the CLI and the outline.
4. Verify source preservation, error behavior and the new child after sync. See the linked OpenSpec tasks for checks.

5. Address PR review: preserve file metadata and concurrent permission changes, make discovery read-only and resolve
   grants at the selected node, then verify visible name errors and refresh-only recovery.

6. Reserve a bottom message bar for status and create errors, verify that Source stays visible, and measure startup and
   creation with the same fixture in debug and release builds.

7. Share each verified format runtime within the project session across the browser, source actions, and sync. Check
   package replacement, current-source validation, and release timings with the same one-file terminal fixture.

8. Draw the browser before initial sync. On the existing worker, warm the verified formats used by tracked files, report
   progress and defer an early open while keeping navigation responsive. Verify terminal disconnect and live-terminal
   signal cleanup with real pseudo-terminals.

9. Share the cached format ownership check with action discovery, report startup format preparation during initial sync,
   replay buffered keys when creation is unavailable, detach read-only discovery at shutdown, and keep the Vim mode
   visible during validation. Verify against regressions and the fast gate.

10. Extend the Rust create grant to inline modules, exercise a tracked nested module from both entry points, and keep
    successful creation visible for a configurable default of one second. Verify the packaged guest, message expiry, and
    the fast gate.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Measured a one-file Rust project in a release build on macOS. With compiled WebAssembly cached, the selection and
post-write sync each prepared the same tree-sitter query in a fresh plugin instance (about one second per preparation
here). Preparing and publishing the insertion took about 7 ms after selection. Opening the draft also prepared the
query. Reopening the already synced project took about 0.4 s. The manual fixture originally used a debug binary.

After runtime reuse, three alternating release runs per version on the same one-file Rust fixture and warmed compilation
cache measured median draft opening at 124 ms (previously 2.58 s). Enter to file write took 64 ms (2.27 s). Enter to
selection took 117 ms (7.46 s). First launch of a fresh project was similar at 3.15 s (3.04 s). The same live browser
rejected an externally changed source, revoked a create grant after replacing a same-version component, and recovered
from a guest trap.

The browser draws before initial sync and prepares the formats used by tracked files on the sync worker. In three
release runs after cleaning up old sessions, the Rust format took 128–140 ms to prepare, and opening a small Rust file
after preparation took 1.3–2.1 ms. The older seconds-scale timings were collected with many orphaned sessions consuming
CPU. Disconnecting the terminal used to leave Crossterm spinning on a dead input stream. The Unix polling backend now
returns on deadline and the browser detects the disconnect.

The final review found that action discovery could ignore an unavailable cached format owner. Discovery and creation now
reject that target before preparing an insertion. A fresh two-format release session reported verification, then
preparation at 0/2 for Markdown and 1/2 for Rust before showing files. An unavailable Create command returned buffered q
to the outline. Shutdown detaches discovery and waits for a confirmed write already in progress. Inline Vim property
errors show the mode while the reader corrects the value.

The Rust release now supports private free functions in inline modules, including the nested morning and evening modules
in the examples project. External declarations do not offer the action. Successful creation shows the new node path for
browser.message_hold_ms milliseconds (default 1000). The fast gate exercised the packaged guest and the browser timer.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Readers and agents can create a named Rust function in an inherent implementation or inline module. Ardent rechecks
format ownership, the source revision and tag permissions before writing. The outline selects the new function and
confirms creation for one second by default. At the maintainer’s request, the full just check passed on macOS after the
final fixes, including formatting, Clippy, 501 workspace tests, the workspace build and 11 recipe tests. All 93 guest
tests, both packaging tests and all 13 OpenSpec specifications also passed validation.
<!-- SECTION:FINAL_SUMMARY:END -->
