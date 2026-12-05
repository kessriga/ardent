---
id: TASK-44
title: Add property declarations to a tag from the outliner
status: To Do
assignee: []
created_date: '2026-12-05 11:14'
updated_date: '2026-12-05 11:27'
labels: []
dependencies:
  - TASK-43
references:
  - TASK-43
type: feature
ordinal: 44000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers can declare properties in project configuration. Let them add a property while inspecting its tag, including its
value type and any restriction on allowed values.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A reader can add a named, typed property to a tag that permits custom properties.
- [ ] #2 The new declaration and its allowed values survive reopening and apply to nodes carrying the tag.
- [ ] #3 Support fixed options and references restricted by tag, including inherited tags.
- [ ] #4 Duplicate names and locked tags produce a diagnostic and leave project data intact.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Changed Markdown is formatted with rumdl
- [ ] #2 README and specs match the new behavior
- [ ] #3 OpenSpec change archived in the same PR when the task has one
- [ ] #4 Record the maintainer’s passing just check after the last code fix.
<!-- DOD:END -->
