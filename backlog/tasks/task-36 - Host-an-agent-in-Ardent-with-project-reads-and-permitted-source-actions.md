---
id: TASK-36
title: Host an agent in Ardent with project reads and permitted source actions
status: Done
assignee:
  - '@codex'
created_date: '2026-12-02 17:01'
updated_date: '2026-12-02 20:53'
labels: []
milestone: m-4
dependencies: []
references:
  - decision-12
  - TASK-31
  - TASK-30
  - TASK-33
  - openspec/changes/archive/2026-12-02-task-36-host-agent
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
- [x] #1 A user can start an agent in Ardent, read project source and address outline nodes by node path.
- [x] #2 Read-only discovery shows the same granted, plugin-supported actions to the outline and agent.
- [x] #3 Signatures give the verb, ordered parameter names and types, required arguments and value constraints.
- [x] #4 Both callers can create rust.fn reset in an eligible impl and receive the new node path after sync.
- [x] #5 Direct requests recheck grants, format ownership, revisions and arguments. Rejection preserves source bytes.
- [x] #6 Ardent owns agent writes. Agent tools cannot modify files or grants directly or run unrestricted commands.
- [x] #7 Local commands and subprocesses, if offered, have writable scratch and OS-enforced read-only project access.
- [x] #8 The restriction covers alternate paths, open handles, Git metadata, tags, configuration, source and plugins.
- [x] #9 Without enforceable isolation, local commands are disabled and the agent can still request permitted actions.
- [x] #10 A ChatGPT sign-in starts a Codex session with the selected outline node path and revision.
- [x] #11 Only Yes in the plan modal authorizes the displayed steps. No or Esc leaves source unchanged.
- [x] #12 Both callers can set visibility and return type using the default Rust grants.
- [x] #13 Create and set each sync independently, producing fn reset() -> u32 {} with its body empty.
- [x] #14 Planning can find and read complete project source files, including files with no outline.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Record the passing full just check run authorized by the maintainer after the last fix when the AGENTS.md
      verification gate requires Cargo. For prose or planning changes only, the documentation checks passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [x] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Establish the project-bound Codex session with ChatGPT sign-in and verify tool restrictions.
2. Share action discovery and checked property edits, including the two default Rust grants.
3. Display and enforce the approved plan, resolving dependent targets after each sync.
4. Exercise the two-step example and failure cases from the outline and hosted session. See the linked OpenSpec tasks
   for verification.

5. Fix the reviewed approval, read, clarification, property and cancellation paths. Cover the reported cases, rebuild
   the Rust package and rerun the full gate.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The final signed-in sample found api/caller.py and returned the created function and return child paths. With an
external edit between the two actions, Ardent reported one completed step, rejected the second, and preserved the
function and the external edit. Missing and unsupported Codex binaries both produced a diagnostic in the modal.

The final fast gate passed all 219 tests. Strict OpenSpec validation passed. Replacing the default Rust component with
its previous create-only release removed the visibility action and a direct request left the sample source
byte-identical.

The maintainer’s first full run found two Clippy errors. The next exposed a shared pseudo-terminal fixture that used the
launching terminal’s width. Reproduced a 50-column browser rendering at 155 columns. Giving each fixture its own
controlling terminal restored the 50-column output, keyboard input, disconnect and signal handling.

The first terminal-fixture fix exposed a macOS exit stall with unread output. Detaching from the launching terminal
while retaining only the fixture descriptors preserved its width and let the child exit without a final read. Verified
both behaviors with the same nested-terminal reproduction.

The remaining browser timeout came from compiling the embedded computed-property interpreter during the first file open.
The fixture now warms it before timing interaction. Its screen assertions and deadlines are intact.

Verified the review fixes with the packaged Rust plugin, including compact signatures and a return type containing a
local const function. A temporary format plugin confirmed that a derived node can discover and edit an inherited source
property. An 8 MiB request blocked on a local provider cancelled in 421 ms and its process and session directory were
cleaned up. The project reader snapshots each file once per planning turn and uses base64 to preserve non-UTF-8 bytes.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The outline and a signed-in ChatGPT session created reset, set its return type to u32 and left its body empty. The
hosted session read a Python caller without an outline. Declining preserved source. An external edit between approved
steps stopped the remaining work. After review, a live sample asked which impl to use and preserved the original request
through the answer. Typing y in the outline left source unchanged. Reopening the plan and accepting it added reset only
to the selected impl. The maintainer authorized the final full gate. After the fixes, just check passed formatting,
Clippy, 524 Rust tests, the workspace build and 11 recipe tests. All 32 browser tests, 221 fast tests, 95 native guest
tests and 2 package tests passed. All 14 OpenSpec items passed strict validation. The six spec changes are archived in
PR 51.
<!-- SECTION:FINAL_SUMMARY:END -->
