---
id: TASK-28
title: Add node tags with inherited properties and colored outline labels
status: In Progress
assignee:
  - '@codex'
created_date: '2026-11-30 21:59'
updated_date: '2026-12-01 09:51'
labels: []
dependencies: []
references:
  - openspec/changes/archive/2026-12-01-task-28-node-tags
  - openspec/changes/archive/2026-12-01-task-28-property-inspection
  - openspec/changes/archive/2026-12-01-task-28-property-breadcrumbs
  - openspec/changes/archive/2026-12-01-task-28-close-property-viewer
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
- [x] #12 Property rows follow inheritance order with shared declarations shown once.
- [x] #13 Each entity inherits description from #root. Each property inherits value-type and visible from #property.
      value-type and visible from #property.
- [x] #14 Pressing p on a selected property inspects its declaration. Esc restores the previous row.
- [x] #15 The property viewer shows the inspection path on its bottom border.
- [x] #16 One q closes property navigation at any depth and returns to the selected node.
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

Order properties by declaration and inheritance. Add the common description field and property metadata, wire the
recursive inspector to the property key, and exercise both entry points in the terminal.

Show the selected node and open declarations on the bottom border. Verify entering, leaving and resizing the viewer.

Route q from property navigation to the selected node. Exercise both entry points and verify value entry and browser
quit.
<!-- SECTION:PLAN:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Each node has a format type and its own values. The example uses two colored custom tags, one shared issue priority and
a separate review priority. Root supplies description. Property declarations supply value type and inline visibility.
The browser orders declarations by inheritance and inspects a selected row with p.

A terminal run verified both inspector entry points, the descriptions, inherited row order and returning to the selected
property with Esc. Editing the review priority preserved the issue priority, node description, deadline and Markdown
source. The rebuilt Markdown and Rust guests supply documented declarations. The final just check-fast passed 143 tests.
The maintainer’s full just check remains pending.

The property viewer shows the inspection path on its bottom border. A terminal run followed the example checkbox through
review.priority and value-type, then returned through both levels with Esc. Render tests covered the same path from
inline selection and the modal, including a narrow border. All 143 fast tests passed after this change.

In property navigation, q now closes all levels and returns to the selected node. A terminal run verified this from the
modal and inline row selection, then quit with a second q from the node. The final just check-fast passed 144 tests. The
maintainer’s full just check is pending.
<!-- SECTION:FINAL_SUMMARY:END -->
