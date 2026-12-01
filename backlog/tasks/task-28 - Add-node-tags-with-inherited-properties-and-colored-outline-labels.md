---
id: TASK-28
title: Add node tags with inherited properties and colored outline labels
status: In Progress
assignee:
  - '@codex'
created_date: '2026-11-30 21:59'
updated_date: '2026-12-01 08:59'
labels: []
dependencies: []
references:
  - openspec/changes/archive/2026-12-01-task-28-node-tags
type: feature
ordinal: 28000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Tags let nodes share property definitions while each node carries its own values. For example, two Markdown checkboxes
share the definition of `checked`, even when one is checked and the other is open. The model follows Tana’s supertags.

This task covers the tag model, the type tags supplied by format plugins, and how the outline displays additional tags
already present on a node. Creating, assigning, and listing custom tags belong to later tasks.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Every node has one immutable `type` property. Its value is a tag defined by the node’s format plugin.
- [x] #2 The optional `tags` property holds a set of additional tags.
- [x] #3 Tags in `type` and `tags` supply property definitions. Each node holds its own values.
- [x] #4 Every tag has a `base` list and inherits property definitions from all direct and indirect base tags.
- [x] #5 Markdown headings have type `markdown.heading` with a `level` property.
- [x] #6 Markdown checkboxes have type `markdown.checkbox` with a boolean `checked` property.
- [x] #7 Rust functions have type `rust.fn` with a `visibility` property.
- [x] #8 The outline appends each additional tag in its own color, as in `item.1 #urgent #review`.
- [x] #9 The outline always omits the type tag. A node with no additional tags has no tag suffix.
- [x] #10 Only custom tags have color. They inherit its definition from #tag.
- [x] #11 A node has one value per declaration. Separate priorities use the shortest distinguishing labels.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Changed Markdown is formatted with rumdl
- [x] #2 README and specs match the new behavior
- [x] #3 OpenSpec change archived in the same PR when the task has one
- [ ] #4 When AGENTS.md requires Cargo, the final summary records the maintainer’s passing `just check` after the last
      fix.
- [x] #5 For prose or planning changes alone, the documentation checks pass.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Implement and verify the tag schema and inherited declaration identity, the format interface and cached node types, then
stored tag assignments, browser editing and the example. Follow the ten checks in
openspec/changes/task-28-node-tags/tasks.md. Run just check-fast and the documentation gate; reserve the full suite for
the maintainer.
<!-- SECTION:PLAN:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Implemented node type tags, inherited property declarations and colored custom tags. The terminal example showed both
tag colors and both priorities. Editing and reopening review.priority preserved issue.priority, the stored deadline and
the Markdown source. The bundled guests returned heading levels, checkbox state and Rust declaration properties. The
agent gate and strict OpenSpec validation passed. The maintainer’s final just check is pending.

Both example priorities now opt into the inline list through their declarations. A terminal check verified that Tab
shows both values alongside checked and deadline. The final just check-fast passed 138 tests.
<!-- SECTION:FINAL_SUMMARY:END -->
