---
id: TASK-50
title: Outline YAML files with a bundled format plugin
status: To Do
assignee: []
created_date: '2026-12-09 14:40'
labels: []
dependencies: []
references:
  - openspec/specs/outline/spec.md
  - guests/README.md
  - >-
    backlog/decisions/decision-8 -
    Run-format-plugins-as-WebAssembly-components.md
type: feature
ordinal: 50000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers need to navigate YAML configuration by key and inspect individual entries in a sequence. A mapping key gives a
node a natural name. Sequence items have no key of their own and can contain identical values, so readers need a
predictable way to tell them apart.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 With the bundled YAML plugin enabled, readers can sync and browse both .yaml and .yml files.
- [ ] #2 Mapping keys label nodes. Selecting a key shows its YAML source, including any nested entries.
- [ ] #3 Sequence items have distinct node paths in source order. Each mapping item groups its own fields.
- [ ] #4 Outline fixtures cover root and nested sequences, repeated scalars, and mappings in block and flow syntax.
- [ ] #5 A documented example shows sequence labels and node paths before and after inserting or reordering an item.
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
