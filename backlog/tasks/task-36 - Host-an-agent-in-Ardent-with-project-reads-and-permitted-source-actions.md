---
id: TASK-36
title: Host an agent in Ardent with project reads and permitted source actions
status: To Do
assignee: []
created_date: '2026-12-02 17:01'
updated_date: '2026-12-02 17:01'
labels: []
milestone: m-4
dependencies: []
references:
  - decision-12
  - TASK-31
  - TASK-30
  - TASK-33
type: feature
ordinal: 36000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A user needs to start an agent in the open project and let it work on the same outline. Use the existing Rust function
creation action to exercise a real hosted session. Ardent owns the project tools and checks every requested source
write. The session must work even when local command execution is unavailable.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A user can start an agent in Ardent, read project source and address outline nodes by node path.
- [ ] #2 Read-only discovery shows the same granted, plugin-supported actions to the outline and agent.
- [ ] #3 Signatures give the verb, ordered parameter names and types, required arguments and value constraints.
- [ ] #4 Both callers can create rust.fn reset in an eligible impl and receive the new node path after sync.
- [ ] #5 Direct requests recheck grants, format ownership, revisions and arguments. Rejection preserves source bytes.
- [ ] #6 Ardent owns agent writes. Agent tools cannot modify files or grants directly or run unrestricted commands.
- [ ] #7 Local commands and subprocesses, if offered, have writable scratch and OS-enforced read-only project access.
- [ ] #8 The restriction covers alternate paths, open handles, Git metadata, tags, configuration, source and plugins.
- [ ] #9 Without enforceable isolation, local commands are disabled and the agent can still request permitted actions.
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
