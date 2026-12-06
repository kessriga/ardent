---
id: TASK-45
title: Pick an allowed value in the outliner
status: Done
assignee:
  - '@codex'
created_date: '2026-12-05 11:15'
updated_date: '2026-12-06 08:19'
labels: []
dependencies:
  - TASK-43
references:
  - TASK-43
  - openspec/changes/archive/2026-12-06-task-43-source-action-coverage
type: feature
ordinal: 45000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers editing a constrained property or filling in an action argument should be able to browse its available values
and choose one from the keyboard.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The picker shows the allowed values for the current property or argument and its target.
- [x] #2 Choosing a literal or reference sets the typed value. Cancelling preserves the previous value.
- [x] #3 An empty list or disabled option cannot be submitted. Unrestricted fields keep their ordinary editor.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Changed Markdown is formatted with rumdl
- [x] #2 README and specs match the new behavior
- [x] #3 OpenSpec change archived in the same PR when the task has one
- [x] #4 Record the maintainer’s passing just check after the last code fix.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Implement the allowed-value dropdown alongside its TASK-43 action and property editors. Verify Boolean, Tag and
explicitly restricted fields, keyboard selection, cancellation and persistence.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The property and creation dropdowns share a choice list. Booleans offer false and true, and tag references use the
resolved catalog. Explicit allowed values take precedence. TASK-43 includes the implementation and the schema change
permitting value-type: tag in project properties. The final gate remains with the maintainer.

Terminal tests verified cancellation, saving a tag reference across a reopen, and disabling an action. The editor tests
verify that empty allowed values cannot submit. All 43 packaged terminal tests passed.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Readers can choose a Boolean, a tag reference, or an explicitly allowed value from the keyboard when editing a property
or creating a node. PR #57 shipped the picker and archived its OpenSpec requirements with TASK-43. TASK-43 records that
the delegated `just check` passed after the final fixes, including 721 workspace tests and 11 recipe tests.
<!-- SECTION:FINAL_SUMMARY:END -->
