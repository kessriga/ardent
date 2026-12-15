---
id: TASK-35
title: Run commands from a command line inside the outline
status: Done
assignee:
  - '@codex'
created_date: '2026-12-01 23:30'
updated_date: '2026-12-15 02:05'
labels: []
dependencies:
  - TASK-33
references:
  - TASK-30
  - openspec/changes/archive/2026-12-15-task-35-message-bar-commands
type: feature
ordinal: 35000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Use the message bar to run a command on the selected outline node or property. Start commands with `>`. For example, on
an eligible inherent Rust impl, `>create rust.fn reset` opens the same preview as the inline draft. Use the command
interface from TASK-33 and the same targets as the TASK-34 menu.

Send ordinary questions to the hosted agent with the selected node and any qualified property. Keep commands available
without an agent.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 `:` opens the bar on a node or inline or modal property. `>` on a row still opens the menu.
- [x] #2 Commands start with `>` and accept full or unique short names, even without an agent.
- [x] #3 Tab completes applicable commands, child types and declared choices. Quotes preserve spaces.
- [x] #4 `>create rust.fn reset` and `>system.create rust.fn reset` create the same child after preview and approval.
- [x] #5 Existing pickers, drafts and prompts collect missing values. Permission and approval checks still apply.
- [x] #6 Invalid, ambiguous or denied commands stay editable with an error. They send no message and make no edit.
- [x] #7 Esc cancels without changing the selection or running a command. Stale choices cannot target replacement rows.
- [x] #8 Questions carry the selected node and any qualified property. Follow-ups and clarifications keep that target.
- [x] #9 The README includes a browser glossary and examples of commands and questions.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Changed Markdown is formatted with rumdl
- [x] #2 README and specs match the new behavior
- [x] #3 OpenSpec change archived in the same PR when the task has one
- [x] #4 Record the passing `just check` after the last fix, run by the maintainer or their delegate.
- [x] #5 For prose or planning changes alone, the documentation checks pass.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Share the message bar across node and property selections. Keep commands separate from agent messages.
2. Reuse menu discovery for completion and route supplied arguments through existing command interactions.
3. Retain the selected property in agent requests and conversation history.
4. Update the README and verify the browser, command and agent scenarios in the linked OpenSpec change.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The message bar and menu share command discovery. A refresh rechecks grants, cancels a pending Enter and preserves the
highlighted choice when the offers match. Warnings appear before command hints. Property questions verify the qualified
property on the original node.

A rejected property write restores the command. A failed sync after a write keeps the sync retry. Invalid workspace
arguments return to the bar for correction, including values entered at a prompt.

Enter leaves an incomplete command such as `>creat` unchanged. The dropdown uses the same columns as the command menu
and sits directly above the input.

Create and Rename share the Actions review and approval keys. Readers can start Create with `o`, the Actions list, the
command menu and the message bar. In temporary Rust and Markdown projects I unfolded the arguments and replacements.
Enter and a repeated approval key left the source unchanged. A fresh `y` inserted one child.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Readers can run commands from the message bar on a node or property without signing in to an agent. Questions and
follow-ups keep the selected target. Create uses the same foldable review as Rename across all entry points.

The maintainer delegated the full check. After fixing the Rename and parameter editing tests to wait for discovery and a
saved value, both `just check-fast` and `RUST_TEST_THREADS=2 just check` passed. I used an isolated copy with the
original example fixtures to preserve a local deadline edit. Formatting, Clippy, the workspace build, 1,345 Rust tests
(including 75 browser tests) and 11 recipe tests passed. Cargo marked seven child-process helpers ignored.

Synced the outline browser and hosted agent specs and archived the change. Markdown formatting and strict OpenSpec
validation passed.
<!-- SECTION:FINAL_SUMMARY:END -->
