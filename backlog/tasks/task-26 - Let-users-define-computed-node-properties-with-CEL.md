---
id: TASK-26
title: Let users define computed node properties with CEL
status: To Do
assignee: []
created_date: '2026-11-30 09:20'
updated_date: '2026-11-30 09:22'
labels: []
dependencies:
  - TASK-23
references:
  - >-
    backlog/decisions/decision-11 -
    Users-define-computed-node-properties-with-CEL.md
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
- [ ] #1 Users can name a CEL property, choose its nodes and see its value on each matching node in the outline.
- [ ] #2 Heading counts include nested checked items, skip plain items and show zero for an empty heading.
- [ ] #3 A formula can count unfinished items with a stored deadline and refresh after a deadline-only edit.
- [ ] #4 Changing the checkbox or the formula refreshes the computed value.
- [ ] #5 Syntax errors, evaluation errors and execution limits identify the failed property and yield no valid result.
- [ ] #6 Project documentation shows how to define and use the two heading counts from decision-11.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 README and specs match the new behavior
- [ ] #2 OpenSpec change archived in the same PR when the task has one
- [ ] #3 Record the maintainer’s final just check for code changes, or passing documentation checks for prose.
- [ ] #4 Changed Markdown is formatted with rumdl.
<!-- DOD:END -->
