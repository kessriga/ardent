---
id: TASK-28
title: Add node tags with inherited properties and colored outline labels
status: Done
assignee:
  - '@codex'
created_date: '2026-11-30 21:59'
updated_date: '2026-12-01 11:19'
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
- [x] #4 When AGENTS.md requires Cargo, the final summary records the maintainer’s passing `just check` after the last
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

Fix the five review cases. Preserve numeric values and typed edit targets, distinguish property labels across providers,
inherit built-in property declarations, and isolate missing format packages. Verify with regression tests and the
example browser.

Repair anchor conflict checks and reserve IDs for preserved entries. Isolate declaration and discovery failures, cache
verified format declarations, and read inspector visibility from the selected legacy property. Recheck all six cases and
run the fast gate.
<!-- SECTION:PLAN:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Each node has a format type and its own values. The example shows two colored tags, one shared issue priority and a
separate review priority. The property viewer orders inherited declarations, shows their metadata and tracks nested
inspection with breadcrumbs. Esc returns one level and q returns to the selected node.

Terminal checks covered both inspector entry points, qualified deadlines, exact numeric saves and rejection of stale
edits. A legacy plugin with opposite visibility settings on two nodes showed the right value on each. An edit on a
healthy file succeeded while an identical file had a syntax error.

Sync preserved deferred assignments, repaired a writable duplicate ID and processed unrelated entries when a directory
was unreadable or a format declaration failed. Restoring access or the plugin recovered the deferred entries. An
unchanged sync reused verified declarations without starting a component runtime.

At the maintainer’s request, `just check` passed on commit `2b69b1b` after the last test fix. It passed formatting,
Clippy, 414 workspace tests, the build and 11 recipe tests. All 150 fast tests, 86 native guest tests, two packaging
tests and 12 strict OpenSpec checks passed.
<!-- SECTION:FINAL_SUMMARY:END -->
