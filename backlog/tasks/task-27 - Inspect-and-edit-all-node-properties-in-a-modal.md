---
id: TASK-27
title: Inspect and edit all node properties in a modal
status: In Progress
assignee:
  - '@codex'
created_date: '2026-11-30 15:39'
updated_date: '2026-11-30 16:28'
labels: []
dependencies: []
references:
  - openspec/changes/archive/2026-11-30-task-27-property-modal
type: feature
ordinal: 27000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Inline visibility lets users keep the outline compact. They need a way to inspect every property on the selected node
without changing their visibility settings.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Pressing p on a node opens a modal listing its visible and hidden properties.
- [x] #2 Inline property navigation keys move the modal selection and keep it in view.
- [x] #3 The edit action respects edit permissions on both visible and hidden properties.
- [x] #4 Esc returns to the selected node and preserves inline expansion.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 OpenSpec change archived in the same PR when the task has one
- [ ] #2 The final summary records the maintainer’s passing just check after the last fix requiring Cargo checks.
- [x] #3 Planning-only changes pass the project documentation checks.
- [x] #4 Changed Markdown is formatted with rumdl.
- [x] #5 README and specs match the new behavior.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Validate edit bindings for all supplied property rows.
2. Open the modal from the outline and reuse property selection, edit targets and editors.
3. Cover empty, hidden, read-only and writable rows, scrolling, remapped keys and reloads.
4. Update the reader guide and run the project verification gate.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Terminal tests exercise default and remapped keys, hidden and duplicate-name rows, resizing, and preserving outline
position. Stored, string and formula editor tests cover validation, save, cancellation and removal of the edit target
during refresh.

The selected property wraps and supports paging. Terminal regression tests cover long Unicode names and values, rejected
drafts in a four-row terminal, and one diagnostic per editor.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Press p on an outline node to inspect every property and edit writable rows. Page Down and Page Up reveal long values
while keeping the same row selected. Rejected drafts stay editable alongside a single error message. The final just
check-fast passed 127 tests. All 11 OpenSpec specs passed strict validation. The maintainer’s full just check is
pending.
<!-- SECTION:FINAL_SUMMARY:END -->
