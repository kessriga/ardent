---
id: TASK-47
title: 'Create project tags, browse tags by source, and assign them from the outline'
status: To Do
assignee: []
created_date: '2026-12-07 07:36'
labels: []
dependencies:
  - TASK-44
references:
  - openspec/specs/node-tags/spec.md
type: feature
ordinal: 47000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers and hosted agents need a shared way to define project tags. A reader tagging a node needs to see which tags
already exist and where they come from. TASK-44 lets readers declare properties on the tags they create.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Readers can create project tags in the outliner. Hosted agents can create them through the agent interface.
- [ ] #2 The tag list shows all available tags, even unused ones, and distinguishes built-in tags from project tags.
- [ ] #3 The list groups format and view plugin tags by supplying plugin, even when plugins share a namespace.
- [ ] #4 An outline shortcut assigns a chosen tag to the selected node, preserving its type and other tags.
- [ ] #5 The outline shows the tag immediately. Both the project tag and its assignment survive reopening.
- [ ] #6 A property added to a new project tag through TASK-44 appears on nodes carrying that tag.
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
