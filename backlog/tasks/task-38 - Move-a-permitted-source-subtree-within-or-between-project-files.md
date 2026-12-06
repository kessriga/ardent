---
id: TASK-38
title: Move a permitted source subtree within or between project files
status: To Do
assignee: []
created_date: '2026-12-02 17:02'
updated_date: '2026-12-06 08:15'
labels: []
milestone: m-4
dependencies:
  - TASK-36
references:
  - decision-12
  - TASK-31
  - TASK-33
  - TASK-46
type: feature
ordinal: 38000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A user or agent needs to move a whole node, including a Rust function, anywhere it is permitted in the project. This
includes reordering it under its current parent (TASK-46) and moving it to a different parent in the same or another
file. Moving across files can leave a partial edit if Ardent stops between writes. Treat relocation and recovery as one
action. The user or agent handles imports, call sites and any other language-aware refactoring. Discovery identifies the
selected node and its descendants as the scope of the move. A sync error after commit tells the caller the move landed.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The outline and agent list eligible destination parents, including the current parent and tracked file roots.
- [ ] #2 Reparenting takes a destination node path. The source must grant move and the parent must accept the node type.
- [ ] #3 The picker omits invalid parents. A direct move to a parent granting only create leaves both files intact.
- [ ] #4 Reject moving a file root, moving into the selected subtree, or moving to an incompatible format.
- [ ] #5 Both callers can reorder siblings or reparent within or across files, keeping descendants, docs and attributes.
- [ ] #6 Only boundary separators may also change. Imports, engine::reset() calls and other unrelated bytes stay intact.
- [ ] #7 Ardent rescans candidates and rechecks both selections, revisions and grants. Rejection changes neither file.
- [ ] #8 Ardent serializes writes and durably identifies both original and intended file states before replacement.
- [ ] #9 After interruption, Ardent finishes a matching pending move before accepting actions or syncing either file.
- [ ] #10 Recovery preserves external edits, names conflicting paths and retains the record for reconciliation.
- [ ] #11 Sync refreshes both files and selects or returns the new path. Retrying sync never repeats a committed move.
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
