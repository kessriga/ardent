---
id: TASK-65
title: Show indentation guides in every foldable tree
status: Done
assignee:
  - '@codex'
created_date: '2026-12-17 15:05'
updated_date: '2026-12-17 19:21'
labels: []
dependencies: []
references:
  - openspec/specs/outline-browser/spec.md
  - openspec/specs/source-actions/spec.md
  - openspec/specs/hosted-agent/spec.md
  - openspec/changes/archive/2026-12-17-task-65-indent-guides
type: enhancement
ordinal: 65000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Blank indentation makes it hard to follow a long branch back to its parent. Readers need the same tree connectors in
Explorer, file outlines, Tags, the Commands catalog and both settings outlines. This also applies to inline properties,
the Inspector, the action list and foldable previews of edits and agent plans.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Show ├─ before each child and └─ before the last or only child. Leave top-level rows clear.
- [x] #2 Continue the vertical line (│) through a subtree only where a later sibling follows at that level.
- [x] #3 Use the whole unfolded tree to choose connectors, even when parents or later siblings are offscreen.
- [x] #4 Folding a branch updates the connectors and keeps any visible inline properties connected to their node.
- [x] #5 Continue guides on wrapped lines without extra arms. Preserve marker and label positions in narrow panes.
- [x] #6 Keep selection, navigation, editing, flat lists, source text and plain-text transcripts unchanged.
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
1. Propose `task-65-indent-guides` in OpenSpec and link it here. Include examples with a single child, nested siblings
   and a folded branch.
2. Determine which displayed rows have later siblings before clipping to the screen. Use the existing two columns per
   level for each connector. Keep the selection cursor and fold markers in place.
3. Test hidden nodes, scrolling, narrow panes, wrapped previews and inline editing. Check both the terminal UI and the
   command-line browser tests.
4. Update the browser guide, run `just check-fast` during implementation and validate the specs. Complete the project’s
   final checks and archive the change with the implementation.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Explorer and Outline draw rows in `crates/ardent-tui/src/render.rs`. Tags, Commands and Settings share Outline. The
Inspector builds nested prefixes in `inspector/folds.rs`. The action list and plan previews draw their own rows in
`project_dialog/action_list.rs` and `project_dialog/review.rs`.

In `tree.rs`, the next-sibling command already skips hidden nodes. Use display order, including inline rows. In the
installed browser at 84 and 38 columns, folding `enum Reading` in `examples/rust/gauge.rs` hid its children but kept
`visibility: pub` visible. That property needs an arm when a child follows and an elbow when the children fold away.

Review wrapping subtracts `prefix.len()` in bytes. Measure connectors in terminal cells. Some tests in
`crates/ardent-cli/tests/browse.rs` split rows at every `│` and would mistake a guide for a pane border.

The browser draws connectors from the unfolded rows before scrolling. Tests cover hidden siblings, nested lists, draft
alignment and wrapped reviews. The connectors stay out of values, Source and transcripts.

I checked examples/rust/gauge.rs in 38- and 84-column terminals. Folding enum Reading changed the arm beside visibility
from ├─ to └─. Unfolding restored the arm at the same column.

Review fixes cover narrow Inspector pages, required fields and literal cursor text. In a terminal, Page Down and Page Up
worked at 13, 14 and 15 columns. At 54 columns the dropdown lined up with the value of `checked*` in both Outline and
Inspector. Explorer now checks the sorted directory listings only for rows on screen.

The browser test for creating a Rust function now waits for the review dialog to close before sending the next key.
After the fixes, `RUST_TEST_THREADS=1 just check-fast` passed, including 365 terminal UI tests and 48 browser tests.
Strict OpenSpec validation passed all 20 items.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The browser connects children to their parents in every foldable tree. Guides follow folds, hidden rows and offscreen
siblings. Narrow panes keep the nearest connectors that fit and leave room to page through Inspector values.

At the maintainer’s request, I ran the full `just check` after the last fix with `RUST_TEST_THREADS=1`. Formatting,
Clippy, the workspace build and all 11 recipe tests passed. The Rust suite passed 1,581 tests, including 365 terminal UI
tests and 76 browser tests. It reported 29 ignored and no failures.

The browser spec includes all three connector requirements and ten scenarios. After archiving the change,
`openspec validate --all --strict` passed all 19 remaining items.
<!-- SECTION:FINAL_SUMMARY:END -->
