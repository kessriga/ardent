---
id: TASK-46
title: Reorder sibling nodes with move-node
status: To Do
assignee: []
created_date: '2026-12-06 08:14'
updated_date: '2026-12-06 08:15'
labels: []
milestone: m-4
dependencies: []
references:
  - TASK-38
  - openspec/specs/source-actions/spec.md
type: feature
ordinal: 46000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers and hosted agents need to change the order of nodes that already share a parent. For example, a reader may want
to move a Markdown section earlier in the same chapter. Deliver sibling reordering first. TASK-38 covers moves anywhere
they are permitted in the project, including this same-parent case.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Compare destination arguments for `move-node` and document the chosen form with an example.
- [ ] #2 The outline and hosted agent can move a permitted node earlier or later among its siblings.
- [ ] #3 After sync, the node keeps its parent, content and descendants. Other siblings keep their relative order.
- [ ] #4 Tests cover first and last positions. Invalid or out-of-parent moves leave the source intact.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 README and specs match the new behavior
- [ ] #2 OpenSpec change archived in the same PR when the task has one
- [ ] #3 Record the maintainer’s passing final just check for code changes or the docs checks for planning alone.
- [ ] #4 Format changed Markdown with rumdl.
<!-- DOD:END -->
