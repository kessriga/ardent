---
id: TASK-60
title: Support one-off and recurring tasks on any tagged node
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-16 09:27'
updated_date: '2026-12-17 14:53'
labels: []
dependencies:
  - TASK-61
  - TASK-64
references:
  - TASK-21
  - openspec/specs/markdown-task/spec.md
  - openspec/specs/plugin-value-types/spec.md
  - >-
    https://www.todoist.com/help/todoist/features/introduction-to-recurring-dates-YUYVJJAV
  - AOM.md
type: feature
ordinal: 60000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A reader can give a Markdown checkbox a deadline, but cannot track the same work on a node in another format. A single
check mark also cannot show that the reader has done two of three repetitions. Give the task plugin responsibility for
scheduling and progress. A task recurs when it inherits `#task.recurring`. Keep Markdown integration in `markdown-task`.

For example, do a task three times per period. The period can be as short as two days or as long as five. The proposed
names are `frequency = 3`, `at-least = 5 days` (longest period) and `at-most = 2 days` (shortest period). Consider
`max-period` and `min-period` for clarity, and a calendar interval value type that pairs a quantity with its unit.

Use Todoist’s `every` and `every!` as references for `repeat-from` (`schedule` or `completion`). Resolve how the bounds
determine the next start and due date, what happens to early or overdue completions, and whether postponing carries
partial progress forward. Include worked examples in the spec.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 `#task.task` works on a non-Markdown node with Markdown disabled.
- [ ] #2 `#task.task` exposes an optional `⁘task.task.due` date, completion status and the current count.
- [ ] #3 With `markdown-task` enabled, every Markdown checkbox inherits `#task.task`.
- [ ] #4 Existing `deadline` dates remain editable as `due` on the same nodes after sync and reopen.
- [ ] #5 Task completion is independent of `checked`. Both actions preserve Markdown source and plugin state.
- [ ] #6 Bounds support days, weeks, months and years. Reject reversed bounds and nonpositive `frequency`.
- [ ] #7 Without a `frequency`, one `markDone` completes a one-off task.
- [ ] #8 With `frequency = 3`, `markDone` counts each call. Only the third completes the task or current period.
- [ ] #9 When a recurring period ends, `markDone` advances `due`, resets the count and keeps the task active.
- [ ] #10 A weekly task due Monday and done Tuesday repeats next Monday from schedule or next Tuesday from completion.
- [ ] #11 `postpone` moves `due` to the next period’s start without recording a completion.
- [ ] #12 Tests cover the two-to-five-day example, partial progress after reopen, missed periods and month ends.
- [ ] #13 `#task.recurring` has base `#task.task` and lists `⁘task.task.due` in `requires`.
- [ ] #14 `#task.recurring` declares recurrence-specific properties and actions. No stored Boolean controls recurrence.
- [ ] #15 A `#task.task` node that loses only `#task.recurring` keeps its due date and can clear it.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [ ] #2 Changed Markdown is formatted with rumdl
- [ ] #3 README and specs match the new behavior
- [ ] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->
