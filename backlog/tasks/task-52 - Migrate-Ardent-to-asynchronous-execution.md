---
id: TASK-52
title: Migrate Ardent to asynchronous execution
status: To Do
assignee: []
created_date: '2026-12-12 21:02'
updated_date: '2026-12-12 21:03'
labels: []
dependencies: []
references:
  - TASK-33
type: task
ordinal: 52000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Ardent starts separate workers for sync, edits, language servers and hosted agents. Each subsystem handles waiting,
cancellation and shutdown on its own. Migrate the application to a common asynchronous execution model so pending
operations can share resources and the terminal stays responsive.

TASK-33 uses asynchronous Wasmtime calls for plugin commands from the outset. It can proceed independently of this
migration.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Startup, file watching, sync, plugins, action previews and edits share an async execution model.
- [ ] #2 Language servers and hosted agents use the same async model for requests and subprocess I/O.
- [ ] #3 Waiting for input, locks or external services requires no dedicated thread per pending operation.
- [ ] #4 Blocking and compute-intensive work leaves other tasks responsive. Document how Ardent isolates it.
- [ ] #5 Tests cover navigation, cancellation and quit during a stall, terminal restoration and child process cleanup.

- [ ] #6 Concurrent edits preserve permission checks, reviewed revisions, write ordering and interruption recovery.
- [ ] #7 Tests distinguish a cancelled edit from a committed edit followed by a failed sync.
- [ ] #8 The terminal, one-shot CLI commands and existing plugin interfaces retain their behavior.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 README and specs match the new behavior
- [ ] #2 OpenSpec change archived in the same PR when the task has one
- [ ] #3 For code changes, record the maintainer’s passing full `just check` after the last fix.
- [ ] #4 For planning or prose changes alone, the documentation checks pass.
- [ ] #5 Changed Markdown is formatted with rumdl.
<!-- DOD:END -->
