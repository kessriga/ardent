---
id: TASK-35
title: Run commands from a command line inside the outline
status: To Do
assignee: []
created_date: '2026-12-01 23:30'
labels: []
dependencies:
  - TASK-33
references:
  - TASK-30
type: feature
ordinal: 35000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A reader who already knows a command should be able to type it against the current selection. For example, with an
inherent Rust impl selected, typing `create rust.fn reset` should run the same action as creating a function through the
inline draft. Use the command interface from TASK-33 for discovery and execution.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The reader can open a command line in the outline and type a command for the current selection.
- [ ] #2 Completion offers only commands and child types applicable to the selected target.
- [ ] #3 Submitting `create rust.fn reset` on an eligible impl creates the named function through the shared action.
- [ ] #4 An invalid or denied command reports the reason and leaves the source intact.
- [ ] #5 Cancelling the command line preserves the selection and runs no command.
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
