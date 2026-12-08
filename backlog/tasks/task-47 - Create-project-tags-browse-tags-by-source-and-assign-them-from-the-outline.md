---
id: TASK-47
title: 'Create project tags, browse tags by source, and assign them from the outline'
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-07 07:36'
updated_date: '2026-12-08 12:12'
labels: []
dependencies:
  - TASK-44
references:
  - openspec/specs/node-tags/spec.md
  - openspec/changes/task-47-project-tags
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
- [x] #1 Readers can create project tags in the outliner. Hosted agents can create them through the agent interface.
- [x] #2 The tag list shows all available tags, even unused ones, and distinguishes built-in tags from project tags.
- [x] #3 The list groups format and view plugin tags by supplying plugin, even when plugins share a namespace.
- [x] #4 An outline shortcut assigns a chosen tag to the selected node, preserving its type and other tags.
- [x] #5 The outline shows the tag immediately. Both the project tag and its assignment survive reopening.
- [x] #6 A property added to a new project tag through TASK-44 appears on nodes carrying that tag.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [ ] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Follow the task-47-project-tags implementation checklist. Resolve tag identity and hierarchy first, then implement
dropdown completion, outline creation and assignment, rename and deletion, and approved hosted-agent creation.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Terminal checks covered browsing an unused tag, adding its property, assigning it to a heading, and creating #review
alongside #reviewer. Reopening kept the assignments and the heading showed the new property. Rename and counted deletion
preserved source text and repaired dependent types.

Review regressions cover property retention when an anchor moves, ambiguous moves, required lists of tags, and names
reserved by plugins. Hosted preview and review validate reference eligibility before approval, and a #property draft
reports its required fields. Terminal checks confirmed that cancellation during a project lock writes nothing, buffered
input stays with its original node, and a cross-format tag appears on the first redraw.

After review, just check-fast passed 152 core tests, 257 terminal UI tests, 18 CLI tests and 72 fast integration tests.
Strict OpenSpec validation passed all 16 items. The maintainer will run the final just check before the OpenSpec
archive.
<!-- SECTION:NOTES:END -->
