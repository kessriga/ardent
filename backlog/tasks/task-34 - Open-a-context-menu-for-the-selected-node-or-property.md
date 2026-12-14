---
id: TASK-34
title: Open a context menu for the selected node or property
status: Done
assignee:
  - '@codex'
created_date: '2026-11-30 23:27'
updated_date: '2026-12-14 10:10'
labels: []
dependencies:
  - TASK-33
references:
  - TASK-27
  - openspec/changes/archive/2026-12-14-task-34-context-menu
type: feature
ordinal: 34000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers need to find the commands available where they are working, including operations on an individual property. For
example, opening the menu on a DateTime property should surface the plugin’s date operations. Opening it on the owning
node should use that node as the target.

Leave the opening gesture, menu layout and interaction with the existing property modal for design exploration. The
command interface owns discovery and invocation.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A reader can open the menu for either the selected node or the selected property.
- [x] #2 The menu offers commands applicable to that target and runs the chosen command through the command interface.
- [x] #3 Dismissing the menu runs no command and preserves the selection.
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
1. Share a searchable dropdown between inline and modal properties. Test filtering, navigation, cancellation and command
   prompts.
2. Add asynchronous node discovery and use the existing creation and review flows. Test stale selections and
   permissions.
3. Update the reader guide and verify the change against the browser spec and project checks.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
A document reload closes the menu so a command cannot act on a replacement row. Create keeps the selected command
through child type selection, preview and approval. The menu hides Create while the file needs a sync retry.

Terminal checks confirmed Ctrl+j/Ctrl+k navigation, filtering in a 20-column terminal and left-aligned command IDs in a
separate column. A key event test covers AltGr.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Added a searchable command menu for outline nodes and properties. The delegated `RUST_TEST_THREADS=2 just check` passed
after the final layout change. Formatting, Clippy, the workspace build, 1,315 Rust tests and 11 recipe tests passed.
Cargo marked seven child-process helpers ignored. All 73 browser tests passed, including menu alignment, scoped edits
and cancellation.

Synced three requirements to the outline browser spec and archived the change. Strict OpenSpec validation and Markdown
formatting passed.
<!-- SECTION:FINAL_SUMMARY:END -->
