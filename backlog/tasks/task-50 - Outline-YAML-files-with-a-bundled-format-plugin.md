---
id: TASK-50
title: Outline YAML files with a bundled format plugin
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-09 14:40'
updated_date: '2026-12-09 15:59'
labels: []
dependencies: []
references:
  - openspec/specs/outline/spec.md
  - guests/README.md
  - >-
    backlog/decisions/decision-8 -
    Run-format-plugins-as-WebAssembly-components.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/computed-node-properties/spec.md
  - openspec/specs/outline-browser/spec.md
  - openspec/changes/task-50-yaml-format
type: feature
ordinal: 50000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers need to navigate YAML configuration by key and inspect individual entries in a sequence. Sequence items can
contain identical values. Each needs its own node path, and readers need a way to recognize an item while its children
are collapsed.

### List positions and labels

`#system.node` declares an optional presentation `label`. An empty label uses the ordinary outline label. The intrinsic
`name`, node path and fingerprint are independent of the presentation. Existing `$label` templates continue to read the
ordinary outline label.

`#utils.li` supplies a read-only integer `index` and an `item-label` template of `$name.$index`. Its default
presentation is `${item-label}`. Count list items in source order starting at one, including a singleton. Apply the same
convention to YAML sequence items and Markdown list items.

`#utils.labeled` supplies a configurable `key-name` and a CEL property `key-value` that reads the scalar content of the
uniquely matching direct child. A project tag such as `#service` composes both utility tags, sets `key-name` to `name`,
and sets its presentation to `${item-label}: ${key-value}`. For `- name: api`, the first row reads `item.1: api`. Moving
the `name` field within that mapping preserves the displayed value. A missing, ambiguous or nonscalar match falls back
to `item.1` and exposes the reason in the inspector.

CEL receives direct `children` in source order. `children[1]` selects the second child. After insertion, deletion or
reordering, the same expression reads the child now at that position. The tag's key lookup examines direct children
only.

### Tag browser and settings

Group the tag browser by namespace using its declared spelling, for example `system`, `utils` and `markdown`. Use
`project` for unqualified project tags. Plugins sharing a namespace contribute to one group. In settings, list `system`
and individual plugin names so readers can configure each provider.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 With the bundled YAML plugin enabled, readers can sync and browse both .yaml and .yml files.
- [ ] #2 Mapping keys label nodes. Selecting a key shows its YAML source, including any nested entries.
- [ ] #3 Sequence items have distinct node paths in source order. Each mapping item groups its own fields.
- [ ] #4 Outline fixtures cover root and nested sequences, repeated scalars, and mappings in block and flow syntax.
- [ ] #5 A documented example shows sequence labels and node paths before and after inserting or reordering an item.
- [ ] #6 YAML and Markdown list items expose a one-based index and display item.1 even in a one-item list.
- [ ] #7 Changing a presentation label preserves the intrinsic name, node path and fingerprint.
- [ ] #8 CEL exposes ordered direct children. Deleting the first child makes children[1] select the former third child.
- [ ] #9 A service shows item.1: api when name is its second field. Switching key-name to id uses the id value.
- [ ] #10 A missing, ambiguous or nonscalar summary falls back to the item label with a reason in the inspector.
- [ ] #11 The tag browser groups by namespace. Settings list system and each plugin separately.
- [ ] #12 Users define #service in project configuration and explicitly assign it to individual YAML items.
- [ ] #13 A test opens the YAML example in examples/ and checks both rows: tagged `item.1: api` and untagged `item.2`.
- [ ] #14 An alias is a leaf at its source location, including when it refers to an enclosing collection.
- [ ] #15 Selecting `api: *base` previews that line. The fields of `defaults: &base` appear only under `defaults`.
- [ ] #16 One document sits under the file root even with ---. Multiple documents use document.1, document.2, and so on.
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

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Follow the linked OpenSpec checklist. Build and package the YAML guest, add the shared list and label declarations,
extend CEL inputs, update catalog and settings grouping, then verify the checked-in example and run the project gates.
<!-- SECTION:PLAN:END -->
