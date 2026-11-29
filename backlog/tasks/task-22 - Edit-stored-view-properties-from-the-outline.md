---
id: TASK-22
title: Edit stored view properties from the outline
status: Done
assignee:
  - '@codex'
created_date: '2026-11-28 12:11'
updated_date: '2026-11-29 20:18'
labels: []
dependencies:
  - TASK-21
references:
  - openspec/specs/ardent-schemas/spec.md
  - openspec/changes/archive/2026-11-29-task-22-edit-stored-properties
type: feature
ordinal: 22000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Edit an existing plugin-owned property on its node in the outline. Start with a stored Markdown deadline. Ardent owns
the view entry and anchor. The view plugin validates the replacement. Adding a missing row is separate work.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A reader can replace an existing checkbox deadline with a valid YYYY-MM-DD date from the outline.
- [x] #2 The saved value appears immediately and after reopening. The source and unrelated view data stay intact.
- [x] #3 Canceling leaves the previous value intact. An invalid value shows the plugin’s reason and leaves disk intact.
- [x] #4 Only writable stored properties can be edited here. Source-derived and computed properties are read-only.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Verification gate passes: cargo fmt --check / cargo clippy --all-targets -- -D warnings / cargo test
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [x] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Declare writable fields in the view plugin manifest and preserve row ownership on load. Validate edits separately from
reading existing values. Save through the host and add the row cursor and value editor to the browser. Verify against
the OpenSpec scenarios and the project gate.

Address review findings in cursor restoration, interruption while saving, concurrent view writes and invalid
writable-field declarations. Reproduce interrupted and stale edits and run the project fast gate.

Fix the second review findings in move recovery, duplicate entry IDs, package-loading errors, pane switching,
removed-file diagnostics and the terminal conflict test. Verify with the fast gate and terminal reproductions.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Review fixes preserve the selected property row through refresh and save, report a removed node, and keep the terminal
responsive during a save. Sync preserves view files with invalid edit declarations. The agreed conflict guarantee covers
writers using the project lock. The README and spec document the final replacement race for ordinary text editors.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Readers can edit an existing plugin-owned property from the outline. The Markdown task plugin accepts a valid YYYY-MM-DD
replacement, including when repairing an old free-text deadline. Terminal checks covered invalid input, cancellation,
saving, and reopening with the source file intact.

Two browsers editing the same deadline retained both drafts until the first save. The second save reported the conflict
and kept its draft. Interrupting a save during lock contention preserved the original view bytes. Tests also covered
recovery of a pending move, duplicate entry IDs across packages, pane switching during editing, and removal of the
selected file.

The full verification gate passed on 2725ecd. It checked formatting, Clippy, the workspace build, 329 Rust tests and 11
installation recipe tests. The separate guest workspace passed 81 Rust tests and doctests, and both guest packaging
tests passed. Strict OpenSpec validation passed all 10 items.
<!-- SECTION:FINAL_SUMMARY:END -->
