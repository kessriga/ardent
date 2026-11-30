---
id: TASK-26
title: Let users define computed node properties with CEL
status: In Progress
assignee:
  - '@codex'
created_date: '2026-11-30 09:20'
updated_date: '2026-11-30 11:13'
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
<!-- SECTION:PLAN:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The browser displayed 3/5 with the Markdown format plugin alone, then 4/5 after a checkbox edit. A stored deadline
stayed visible when another view file broke. A document-wide work limit stopped a costly formula while a second formula
still rendered on the last heading. Both refreshed after a rule edit. Invalid format selectors now produce configuration
errors, and the CEL API exposes typed failures. The fast gate passed 118 tests and all 11 specs passed strict
validation. The maintainer’s final just check is pending.
<!-- SECTION:FINAL_SUMMARY:END -->
