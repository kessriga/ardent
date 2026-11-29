---
id: TASK-22
title: Edit stored view properties from the outline
status: In Progress
assignee:
  - '@codex'
created_date: '2026-11-28 12:11'
updated_date: '2026-11-29 19:21'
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
- [ ] #1 Verification gate passes: cargo fmt --check / cargo clippy --all-targets -- -D warnings / cargo test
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
Implemented editing existing plugin-owned fields from the outline. The packaged Markdown task plugin requires a valid
YYYY-MM-DD replacement and accepts existing free text for repair. The terminal example confirmed rejection,
cancellation, save, reopen, conflict detection and unchanged source. The fast gate and strict OpenSpec validation
passed. The maintainer’s final just check is pending.

Verified two simultaneous browser drafts: the first saved and the second retained its draft and reported the conflict.
Ctrl-C during lock contention exited with the original view bytes intact.

Verified that a save leaves both ends of a pending move intact, repair recovers one entry, and a healthy deadline stays
editable when an invalid package owns a duplicate ID. Terminal checks covered Shift+Tab with a draft, file removal while
the explorer has focus, and a conflict diagnostic wrapped mid-word. The fast gate passed 82 tests.
<!-- SECTION:FINAL_SUMMARY:END -->
