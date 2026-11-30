---
id: TASK-26
title: Let users define computed node properties with CEL
status: In Progress
assignee:
  - '@codex'
created_date: '2026-11-30 09:20'
updated_date: '2026-11-30 15:04'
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
- [x] #1 Users can define a CEL property on one exact node path and see it only on that node.
- [x] #2 Heading counts include checkbox items under their nearest heading, skip plain items and subheadings, and show
      zero for an empty section.
- [x] #3 A formula can count unfinished items with a stored deadline and refresh after a deadline-only edit.
- [x] #4 Changing the checkbox or the formula refreshes the computed value.
- [x] #5 Syntax errors, evaluation errors and execution limits identify the failed property and yield no valid result.
- [x] #6 Project documentation shows how to define and use the two heading counts from decision-11.
- [x] #7 The name template refreshes progress in the outline and preserves the source heading and node path.
- [x] #8 Users edit string templates inline and CEL formulas in a floating editor. Saving or canceling on one node
      preserves other nodes’ definitions.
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
Bind definitions to the exact node path. Use the existing inline editor for string templates and a floating editor for
CEL. Verify section-local counts and persistence in the Evening shift / East ladder example.

Halve the formula window dimensions, show the active editing mode in the window, and verify Standard and Vim editing on
multiline formulas.

Show editing shortcuts in the formula window border and verify the personal Vim preference through the normal browser
startup.

Add Vim Normal commands x and r to both property editors. Verify Unicode characters, line boundaries, replacement
cancellation and saving.

Use a vertical terminal cursor in Vim Insert and keep the block caret in Normal. Verify both editor surfaces and
terminal restoration.

Fix the five PR review cases. Keep CEL results literal, resolve conditional view dependencies, refresh saved definitions
before reopening, and preserve node ownership and unrelated theme settings on YAML saves. Verify each case in the
terminal browser.
<!-- SECTION:PLAN:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Only Evening shift / East ladder has the progress example. The terminal browser showed local counts, edited name and
another string inline, and saved and repaired CEL in the floating editor. The changes survived a fresh process and left
Morning shift / East ladder and the source heading untouched. The centered formula window measures 35 by 9 cells on an
80 by 24 terminal. Verified both presets and multiline Vim motion. With the personal Vim preference loaded at startup, a
terminal session entered Insert, returned to Normal, and saved a formula. The formula title showed the property name. In
the bottom border, one dash separated the left corner from NORMAL or INSERT, followed by shortcuts. In both editors, x
deleted a character, r replaced one, and Insert switched the block cursor to a vertical bar. Exiting during Insert
restored the terminal cursor. After the PR review, the browser preserved a literal $5 in a formula and its heading. A
conditional lookup succeeded with an unrelated view broken. A saved formula reopened immediately and accepted a second
save. Editing an aliased heading preserved its sibling’s value, and an invalid theme selector survived a successful
property edit. All 124 fast tests and all 11 strict OpenSpec checks passed. The full `just check` passed on `adab242`,
including formatting, Clippy, the workspace build, 380 Rust tests and 11 recipe tests.
<!-- SECTION:FINAL_SUMMARY:END -->
