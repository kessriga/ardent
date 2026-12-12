---
id: TASK-33
title: Define and run commands on a node or property
status: In Progress
assignee:
  - '@codex'
created_date: '2026-11-30 23:27'
updated_date: '2026-12-12 22:01'
labels: []
dependencies:
  - TASK-53
references:
  - TASK-31
  - TASK-32
  - TASK-52
  - AOM.md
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
- [ ] #5 Plugin commands use Wasmtime async from the outset. Waiting for input or approval needs no dedicated thread.
- [ ] #6 A test plugin resumes in place after a prompt. The terminal stays responsive during the wait.

- [ ] #7 Cancellation discards the preview. Approval rechecks grants and revisions and applies only the reviewed edit.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Changed Markdown is formatted with rumdl
- [ ] #2 README and specs match the new behavior
- [ ] #3 OpenSpec change archived in the same PR when the task has one
- [ ] #4 For code or input changes, record the maintainer’s passing just check after the last fix.
- [ ] #5 For prose or planning changes alone, the documentation checks pass.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Define how Ardent and plugins declare commands that inherit from `#command`. Share target discovery, arguments and
   results across the callers in TASK-34 and TASK-35.
2. Use asynchronous Wasmtime host calls for plugin commands. Let authors write sequential code for prompts, results,
   confirmations and edit reviews. Release project locks before waiting for a response.
3. Exercise the interface with semantic rename, a permitted structural action and both DateTime commands. Cover
   cancellation, stale targets and denied writes.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Ardent and plugins supply command entities and their code. Use `>` for commands and `⁘root.commands` for membership. The
datetime provider can declare commands on `#datetime.date-property` once TASK-53 lands.

Plugin commands must start with async execution. They do not depend on TASK-52. Ardent owns the interaction and approval
of the exact proposed edit. Use `Formula` for pure CEL. An action’s `call` has type `Operation` and contains a single
effectful function call with arguments. Only executing the action invokes it. The function may return no value.

Offer Next date and Previous date only for a populated, valid, writable DateTime property. Each command writes the
result through the permitted property edit. If the target becomes read-only, reject the command without writing. The
pure CEL functions remain available for read-only values.
<!-- SECTION:NOTES:END -->
