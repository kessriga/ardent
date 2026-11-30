---
id: TASK-33
title: Define and run commands on a node or property
status: To Do
assignee: []
created_date: '2026-11-30 23:27'
updated_date: '2026-11-30 23:28'
labels: []
dependencies: []
references:
  - TASK-31
  - TASK-32
type: feature
ordinal: 33000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers need a way to discover what they can do with the selected node or property. A node might offer the permitted
`create rust.fn` source action from TASK-30. A DateTime property might offer the same next-date and previous-date
operations that its plugin exposes to CEL in TASK-32.

Settle how commands declare their targets, take arguments, and report a result. Decide when invoking an operation
displays a value or writes it back, including what happens on a read-only property. Use TASK-31 for the rules governing
source edits. The context menu will be one caller of this interface.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A caller can discover applicable commands for a selected node and for a specific property on it.
- [ ] #2 A caller can invoke a permitted node action. Source edits follow the action permissions from TASK-31.
- [ ] #3 Examples specify the result, any write, and the behavior for an inapplicable or read-only target.
- [ ] #4 Run next date or previous date on the selected DateTime property through the command interface.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Changed Markdown is formatted with rumdl
- [ ] #2 README and specs match the new behavior
- [ ] #3 OpenSpec change archived in the same PR when the task has one
- [ ] #4 For code or input changes, record the maintainer’s passing just check after the last fix.
- [ ] #5 For prose or planning changes alone, the documentation checks pass.
<!-- DOD:END -->
