---
id: TASK-21
title: Treat Markdown checkboxes as tasks with the markdown-task view plugin
status: Done
assignee:
  - '@codex'
created_date: '2026-11-28 12:11'
updated_date: '2026-11-29 12:28'
labels: []
dependencies:
  - TASK-20
references:
  - openspec/specs/ardent-layout/spec.md
  - openspec/specs/ardent-schemas/spec.md
  - openspec/changes/archive/2026-11-29-task-21-markdown-task
type: feature
ordinal: 21000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The `markdown-task` view plugin treats Markdown checkboxes as tasks. Its first feature is an optional `deadline`
property. The checkbox and its text live in Markdown. The plugin stores the deadline in the view entry anchored to that
checkbox. A fixture with a stored deadline demonstrates the feature before the property editor exists.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 With `markdown-task` enabled, the checkbox shows its stored `deadline: 2026-12-01` beside `checked`.
- [x] #2 Only the checkbox named by the entry’s anchor shows that deadline. Plain list items have no deadline.
- [x] #3 For `notes.md`, `markdown-task` stores the `deadline` field in `.ardent/views/notes.md/markdown-task.yaml`.
- [x] #4 After a cache rebuild and reopen, the same checkbox shows its deadline and the Markdown source is unchanged.
- [x] #5 With `markdown-task` absent, the checkbox shows `checked` and omits `deadline`.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Changed Markdown is formatted with rumdl
- [x] #2 README and specs match the new behavior
- [x] #3 OpenSpec change archived in the same PR when the task has one
- [x] #4 The maintainer has run `just check` manually after the last fix and recorded a passing result here.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Follow the linked OpenSpec checklist to bind stored views, ship markdown-task, and verify inline deadlines with the
packaged guest and the examples project. Use the accepted path-first rule when a sibling occupies an existing node path.

Address PR review by reconciling stored entries after every source scan, repairing missing host metadata, and supplying
project outlines and backlinks to stored plugins. Cover moves, repeated syncs, and both component imports with
regression tests.

Address the second review: isolate shared file access and failed moves, preserve interrupted moves across cache
deletion, honor quotes and normalized fields, and avoid reparsing unchanged outlines or colliding with package
verification records. Verify with regression tests and the final full suite.
<!-- SECTION:PLAN:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The bundled markdown-task view plugin displays a stored deadline beneath the anchored Markdown checkbox. The terminal
integration test covers sibling selection, live edits, cache rebuild, reopen, and disabled or missing packages.
Rebuilding preserves the Markdown and valid view file byte for byte. Anchors follow the path-first rule from decisions 1
and 2.

Sync now saves recovered anchors and refreshed fingerprints, moves entries across files even while a view plugin is
disabled, and fills missing IDs and creation times. Stored view plugins can query outlines and backlink summaries. CLI,
terminal and recovery tests cover these behaviors, including an unreadable destination and interrupted moves. The
workspace gate, guest checks and strict OpenSpec validation passed.

Fixed the second review findings for move recovery, size limits, Windows permissions, quote anchors, normalized fields
and sync caching. The fast gate, targeted regressions, guest tests and strict OpenSpec checks passed. After PR #32
merged, `just check` passed on merge commit `f2f85fd`. It covered formatting, Clippy, workspace tests, the build, and
all 11 recipe tests.
<!-- SECTION:FINAL_SUMMARY:END -->
