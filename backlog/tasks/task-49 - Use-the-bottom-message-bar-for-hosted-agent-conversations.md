---
id: TASK-49
title: Use the bottom message bar for hosted agent conversations
status: To Do
assignee: []
created_date: '2026-12-09 00:22'
updated_date: '2026-12-09 00:22'
labels: []
dependencies: []
references:
  - TASK-36
  - openspec/specs/hosted-agent/spec.md
  - openspec/specs/outline-browser/spec.md
type: feature
ordinal: 49000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The outline currently opens an Ask agent dialog with `g`. Retire that dialog and its shortcut. Use the bottom message
bar for the whole conversation so readers can ask a question and follow the answer from the outline. The same bar is
intended for future commands. Command syntax and execution are outside this task.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 From normal navigation, `:` puts the cursor in the bottom message bar in insert mode.
- [ ] #2 Printable navigation keys insert text. The opening `:` stays out of the draft.
- [ ] #3 Enter sends a nonblank draft to the hosted agent with the selected outline context.
- [ ] #4 All agent requests, replies, clarifications, and follow-ups go through the bar, including resumed exchanges.
- [ ] #5 Esc returns focus to the previous pane without sending. Submitting a blank draft sends nothing.
- [ ] #6 Status messages, progress, and errors stay readable and preserve the draft when they arrive.
- [ ] #7 Sending chat text never authorizes a source edit. The reader explicitly approves the proposed plan.
- [ ] #8 The Ask agent dialog is gone. The default keymap and key hints no longer offer `g` for agent conversations.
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
