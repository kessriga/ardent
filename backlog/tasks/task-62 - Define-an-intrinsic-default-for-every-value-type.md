---
id: TASK-62
title: Define an intrinsic default for every value type
status: To Do
assignee: []
created_date: '2026-12-16 11:05'
updated_date: '2026-12-16 11:07'
labels: []
dependencies: []
references:
  - AOM.md
  - openspec/specs/plugin-value-types/spec.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/outline-browser/spec.md
type: feature
ordinal: 62000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
When a tag starts requiring a property, a project may already have hundreds of nodes without a value. Ardent needs a
consistent starting value for each type, including types that plugins supply. TASK-61 covers when to prompt the reader
and how to apply a new requirement to existing nodes.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Every built-in and plugin value type defines one fixed intrinsic default. Readers cannot change it.
- [ ] #2 Boolean defaults to `false`, numbers to zero, String to `""`, List to `[]` and Reference to no target.
- [ ] #3 Document and test the intrinsic default for each composite type, including `datetime.DateTime`.
- [ ] #4 A property can specify its own default. It takes precedence without changing the type or other properties.
- [ ] #5 An unset optional property can stay unset. A default never replaces an existing value.
- [ ] #6 Validation rejects zero outside a property's range and no target for a required Reference.
- [ ] #7 Tests distinguish an unset property from a saved `false` or zero after sync and reopen.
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
