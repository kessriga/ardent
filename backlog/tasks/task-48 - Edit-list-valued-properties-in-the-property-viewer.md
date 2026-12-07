---
id: TASK-48
title: Edit list-valued properties in the property viewer
status: To Do
assignee: []
created_date: '2026-12-07 12:39'
labels: []
dependencies: []
references:
  - TASK-44
type: feature
ordinal: 48000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers can inspect list-valued properties, but they need a way to work with individual items in the TUI. A property
declaration’s allowed-values list is one such list on both project tags and outline nodes.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Readers can add, edit and remove list items. Other items keep their values and order.
- [ ] #2 Readers can add the first item to an empty list and remove the last item from a writable list.
- [ ] #3 Editing allowed-values on a tag or node updates its picker and persists after reopening.
- [ ] #4 Cancelling, entering an invalid item or excluding a saved value preserves the list and saved values.
- [ ] #5 A final owner permits edits to an existing writable list.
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
