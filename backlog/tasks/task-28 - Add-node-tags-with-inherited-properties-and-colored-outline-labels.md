---
id: TASK-28
title: Add node tags with inherited properties and colored outline labels
status: In Progress
assignee:
  - '@codex'
created_date: '2026-11-30 21:59'
updated_date: '2026-11-30 23:14'
labels: []
dependencies: []
references:
  - openspec/changes/task-28-node-tags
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
- [ ] #1 Every node has one immutable `type` property. Its value is a tag defined by the node’s format plugin.
- [ ] #2 The optional `tags` property holds a set of additional tags.
- [ ] #3 Tags in `type` and `tags` supply property definitions. Each node holds its own values.
- [ ] #4 Every tag has a `base` list and inherits property definitions from all direct and indirect base tags.
- [ ] #5 Markdown headings have type `markdown.heading` with a `level` property.
- [ ] #6 Markdown checkboxes have type `markdown.checkbox` with a boolean `checked` property.
- [ ] #7 Rust functions have type `rust.fn` with a `visibility` property.
- [ ] #8 The outline appends each additional tag in its own color, as in `item.1 #urgent #review`.
- [ ] #9 The outline always omits the type tag. A node with no additional tags has no tag suffix.
- [ ] #10 Only custom tags have color. They inherit its definition from #tag.
- [ ] #11 A node has one value per declaration. Separate priorities use the shortest distinguishing labels.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Changed Markdown is formatted with rumdl
- [ ] #2 README and specs match the new behavior
- [ ] #3 OpenSpec change archived in the same PR when the task has one
- [ ] #4 When AGENTS.md requires Cargo, the final summary records the maintainer’s passing `just check` after the last
      fix.
- [ ] #5 For prose or planning changes alone, the documentation checks pass.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Prepare the OpenSpec proposal, design, spec changes, and implementation checklist. Validate the proposal against the
agreed tag model and the two-tag example.
<!-- SECTION:PLAN:END -->
