---
id: TASK-31
title: Define source-editing actions for the outline and agents
status: To Do
assignee: []
created_date: '2026-11-30 22:26'
labels: []
dependencies: []
references:
  - TASK-30
type: spike
ordinal: 31000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-30 introduces tag-defined actions with `create rust.fn` as the first source edit. People using the outline and
agents working on the same code need a common way to learn which edits a node permits, request an edit, and understand
the result.

An agent must make every source change through a permitted action. If the agent can write the file directly, it can
bypass the tag rules. Decide how to enforce that boundary and which verbs and parameters cover the intended edits. The
deliverable is a Backlog decision.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A Backlog decision defines the verbs, starting with `create`, `move`, and `delete`, and the edits each permits.
- [ ] #2 Each verb specifies its target, parameter names and types, valid values, and effect on source and outline.
- [ ] #3 The decision shows how an outline user and an agent discover and invoke permitted actions on the same node.
- [ ] #4 Both callers follow the same tag permissions and parameter checks. A rejected request leaves source intact.
- [ ] #5 The decision identifies who can write source and how the agent’s execution environment blocks direct writes.
- [ ] #6 Worked examples cover `create rust.fn` in an `impl` block, a move, a deletion, and a denied edit.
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
