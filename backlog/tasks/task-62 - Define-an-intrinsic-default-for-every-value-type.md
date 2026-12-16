---
id: TASK-62
title: Define an intrinsic default for every value type
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-16 11:05'
updated_date: '2026-12-16 12:01'
labels: []
dependencies: []
references:
  - AOM.md
  - openspec/specs/plugin-value-types/spec.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/outline-browser/spec.md
  - openspec/changes/task-62-intrinsic-defaults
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
- [ ] #1 Each built-in and plugin type defines a fixed intrinsic default. It may be absence. Readers cannot change it.
- [ ] #2 Boolean defaults to `false`, numbers to zero, String to `""`, List to `[]` and Reference to no target.
- [ ] #3 Document and test each composite default. Range defaults to `0..0` and `datetime.DateTime` to no date.
- [ ] #4 A property can specify its own default. It takes precedence without changing the type or other properties.
- [ ] #5 Assigning a tag leaves missing optional properties unset. A default never replaces an existing value.
- [ ] #6 Reject out-of-range intrinsic zero at use and absence for a required Reference or `datetime.DateTime`.
- [ ] #7 After sync and reopen, distinguish an unset property from a saved `false`, `0`, `""` or `[]`.
- [ ] #8 Reject invalid explicit defaults when saving the property declaration. Keep the previous declaration intact.
- [ ] #9 `x` (`@unset-value`) clears writable optional values without applying defaults. Block it on required rows.
- [ ] #10 Test every built-in default in AOM.md. Test plugins that supply a value and plugins that declare absence.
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
