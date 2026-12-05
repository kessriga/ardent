---
id: TASK-45
title: Pick an allowed value in the outliner
status: To Do
assignee: []
created_date: '2026-12-05 11:15'
updated_date: '2026-12-05 11:27'
labels: []
dependencies:
  - TASK-43
references:
  - TASK-43
type: feature
ordinal: 45000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers editing a constrained property or filling in an action argument should be able to browse its available values
and choose one from the keyboard.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The picker shows the allowed values for the current property or argument and its target.
- [ ] #2 Choosing a literal or reference sets the typed value. Cancelling preserves the previous value.
- [ ] #3 An empty list or disabled option cannot be submitted. Unrestricted fields keep their ordinary editor.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Changed Markdown is formatted with rumdl
- [ ] #2 README and specs match the new behavior
- [ ] #3 OpenSpec change archived in the same PR when the task has one
- [ ] #4 Record the maintainer’s passing just check after the last code fix.
<!-- DOD:END -->
