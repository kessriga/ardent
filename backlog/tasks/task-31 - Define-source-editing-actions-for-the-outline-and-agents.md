---
id: TASK-31
title: Define source-editing actions for the outline and agents
status: Done
assignee:
  - '@codex'
created_date: '2026-11-30 22:26'
updated_date: '2026-12-02 16:41'
labels: []
dependencies: []
references:
  - TASK-30
  - decision-12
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
- [x] #1 A Backlog decision defines the verbs, starting with `create`, `move`, and `delete`, and the edits each permits.
- [x] #2 Each verb specifies its target, parameter names and types, valid values, and effect on source and outline.
- [x] #3 The decision shows how an outline user and an agent discover and invoke permitted actions on the same node.
- [x] #4 Both callers follow the same tag permissions and parameter checks. A rejected request leaves source intact.
- [x] #5 The decision identifies who can write source and how the agent’s execution environment blocks direct writes.
- [x] #6 Worked examples cover `create rust.fn` in an `impl` block, a move, a deletion, and a denied edit.
- [x] #7 A worked example moves a node between two project files and covers recovery after interruption.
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
1. Use TASK-30 and the source-actions and Rust format specs to document the existing create contract.
2. Describe an Ardent-hosted agent and how the host mediates every project write. Review the boundary with the
   maintainer.
3. Define create, move and delete for both callers. Cover grants at both ends of a move, cross-file recovery and the
   effect on language references.
4. Trace the four worked examples against the acceptance criteria, format the Markdown and read the records back.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
TASK-30 already exposes action list and action run. Both the outline and CLI recheck the target before writing. The CLI
distinguishes a committed write followed by a sync failure from a rejected request. Preserve that distinction for move
and delete.

The maintainer requires moves between files in the same project. Use a function moving between modules as the worked
example. Separate the source relocation from any import and call-site edits needed to preserve behavior. The proposed
host design lets Ardent itself receive requests from the agent and use the outline’s existing checks.

The maintainer confirmed that Ardent hosts the agent. The user or agent owns language-aware refactoring, including
imports and call sites. Ardent validates structural edits and permission at each affected node.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decision 12 defines a shared action interface for the outline and the hosted agent. It covers create, move across
project files, delete, denied requests and recovery after an interrupted move. A structural move leaves dependent code
edits to the user or agent. Verified the examples and the decision through Backlog. The documentation checks passed.
This spike changes no runtime behavior or OpenSpec requirements.
<!-- SECTION:FINAL_SUMMARY:END -->
