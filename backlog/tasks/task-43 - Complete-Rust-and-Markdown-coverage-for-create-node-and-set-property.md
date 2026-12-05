---
id: TASK-43
title: Complete Rust and Markdown coverage for create-node and set-property
status: To Do
assignee: []
created_date: '2026-12-05 01:02'
updated_date: '2026-12-05 01:03'
labels: []
dependencies:
  - TASK-42
references:
  - openspec/specs/source-actions/spec.md
  - openspec/specs/node-tags/spec.md
type: feature
ordinal: 43000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers and hosted agents need to build and edit a Rust or Markdown outline through its format plugin. TASK-42 groups
the choices that plugins already offer. This task fills the gaps in those choices, including setting the declared type
of a Rust field.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Each Rust and Markdown parent offers every valid child type permitted by its tags through @create-node.
- [ ] #2 Each Rust and Markdown node offers every editable source property through @set-property.
- [ ] #3 Edits cover Rust field types and Markdown heading levels, preserve surrounding source and survive sync.
- [ ] #4 The action picker and hosted agent expose the same choices, ordered arguments and constraints.

- [ ] #5 Both entry points can create a child under its parent and then set a property on the new node.
- [ ] #6 Tests cover every valid parent-child pair and editable property. Invalid or disabled edits write nothing.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 README and specs match the new behavior
- [ ] #2 OpenSpec change archived in the same PR when the task has one
- [ ] #3 Record the maintainer’s passing just check after the last code fix. For planning alone, run the docs checks.
- [ ] #4 Format changed Markdown with rumdl.
<!-- DOD:END -->
