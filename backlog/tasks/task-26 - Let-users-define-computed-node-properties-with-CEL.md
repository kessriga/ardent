---
id: TASK-26
title: Let users define computed node properties with CEL
status: In Progress
assignee:
  - '@codex'
created_date: '2026-11-30 09:20'
updated_date: '2026-11-30 12:05'
labels: []
dependencies:
  - TASK-23
references:
  - >-
    backlog/decisions/decision-11 -
    Users-define-computed-node-properties-with-CEL.md
  - openspec/changes/archive/2026-11-30-task-26-computed-properties
type: feature
ordinal: 26000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers want properties that they can define for their own project. A Markdown heading might show the number of checked
items below it, or the number of unfinished items with a stored deadline. Decision 11 chooses CEL and records the
inputs, examples and open design questions.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Users can name a CEL property, choose its nodes and see its value on each matching node in the outline.
- [x] #2 Heading counts include nested checked items, skip plain items and show zero for an empty heading.
- [x] #3 A formula can count unfinished items with a stored deadline and refresh after a deadline-only edit.
- [x] #4 Changing the checkbox or the formula refreshes the computed value.
- [x] #5 Syntax errors, evaluation errors and execution limits identify the failed property and yield no valid result.
- [x] #6 Project documentation shows how to define and use the two heading counts from decision-11.
- [x] #7 The name template refreshes progress in the outline and preserves the source heading and node path.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 README and specs match the new behavior
- [x] #2 OpenSpec change archived in the same PR when the task has one
- [ ] #3 Record the maintainer’s final just check for code changes, or passing documentation checks for prose.
- [x] #4 Changed Markdown is formatted with rumdl.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Follow the linked OpenSpec checklist. First qualify an evaluator with an enforceable work limit. Then load project
rules, evaluate current source and stored inputs, and render read-only properties and the optional name template.

Fix the review findings by tracking which views each formula reads, sharing a bounded evaluation allowance across a
document, validating format selectors, and returning typed errors. Exercise provider failure and recovery, budget
exhaustion, and configuration validation before updating PR 39.

Keep outline navigation active when a node has no inline property rows. Enable checked and total counts in the existing
shift-log example and verify the example in the terminal.
<!-- SECTION:PLAN:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The browser displays checked and total counts from the Markdown format plugin alone. Checkbox, deadline and formula
edits refresh computed values. The full just check passed on c0dd238 before the property navigation fix. On the revised
branch, just check-fast passed all 120 tests. In the terminal, pressing e on the shift-log file kept outline navigation
active, and checking a fourth task changed Evening shift [3/5] to [4/5] with its Markdown heading intact. The
maintainer’s full check on these changes is pending.
<!-- SECTION:FINAL_SUMMARY:END -->
