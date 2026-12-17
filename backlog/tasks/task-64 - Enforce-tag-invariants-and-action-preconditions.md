---
id: TASK-64
title: Enforce tag invariants and action preconditions
status: To Do
assignee: []
created_date: '2026-12-17 14:52'
labels: []
dependencies: []
references:
  - TASK-60
  - TASK-61
  - TASK-63
  - AOM.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/computed-node-properties/spec.md
  - openspec/specs/source-actions/spec.md
  - openspec/specs/commands/spec.md
  - openspec/specs/sync/spec.md
type: feature
ordinal: 64000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A valid property value can still leave an entity in an invalid state. In TASK-60, lowering the frequency of an active
task to its current count would silently complete it. A tag invariant checks the resulting state across properties. An
action precondition answers a different question. Can the reader run this action now? A task waiting for its next period
is valid, but the reader cannot run `markDone` yet.

Use pure Common Expression Language (CEL) formulas and explain failed checks to the caller. Apply the same rules to the
terminal, direct calls and agent requests. Use fixtures for the examples so this work can land before TASK-60. The task
plugin and its scheduling rules belong to TASK-60.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Tags can declare invariants and actions can declare preconditions as Boolean CEL formulas with messages.
- [ ] #2 Project and plugin rules use the same checks. Evaluating a rule has no side effects.
- [ ] #3 `⁘system.tag.invariants` combines rules by union through `base` and `tags`. Descendants retain them.
- [ ] #4 Creation, assignment and edits validate the final effective values of every affected entity before saving.
- [ ] #5 A change to inherited values fails if it would violate an invariant on a descendant.
- [ ] #6 A single action may change several values together if the complete result satisfies all invariants.
- [ ] #7 Discovery explains unmet preconditions when inputs are known. Passing a check grants no permission.
- [ ] #8 All callers recheck preconditions on current state and arguments before execution, including after review.
- [ ] #9 False, absent or invalid results block the write and identify the rule and target. No partial edits remain.
- [ ] #10 Sync reports invariant violations from external edits, preserves the data and allows a corrective edit.
- [ ] #11 Tests reject lowering `frequency` to 2 on an active task with 2 of 3 repetitions complete.
- [ ] #12 Tests block `markDone` before the next period starts and allow it on the start date with a valid grant.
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
