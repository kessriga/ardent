---
id: TASK-34
title: Open a context menu for the selected node or property
status: To Do
assignee: []
created_date: '2026-11-30 23:27'
updated_date: '2026-11-30 23:28'
labels: []
dependencies:
  - TASK-33
references:
  - TASK-27
type: feature
ordinal: 34000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers need to find the commands available where they are working, including operations on an individual property. For
example, opening the menu on a DateTime property should surface the plugin’s date operations. Opening it on the owning
node should use that node as the target.

Leave the opening gesture, menu layout and interaction with the existing property modal for design exploration. The
command interface owns discovery and invocation.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A reader can open the menu for either the selected node or the selected property.
- [ ] #2 The menu offers commands applicable to that target and runs the chosen command through the command interface.
- [ ] #3 Dismissing the menu runs no command and preserves the selection.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Changed Markdown is formatted with rumdl
- [ ] #2 README and specs match the new behavior
- [ ] #3 OpenSpec change archived in the same PR when the task has one
- [ ] #4 For code or input changes, record the maintainer’s passing just check after the last fix.
- [ ] #5 For prose or planning changes alone, the documentation checks pass.
<!-- DOD:END -->
