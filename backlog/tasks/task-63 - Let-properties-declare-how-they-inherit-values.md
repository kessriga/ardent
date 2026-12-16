---
id: TASK-63
title: Let properties declare how they inherit values
status: To Do
assignee: []
created_date: '2026-12-16 11:06'
updated_date: '2026-12-16 11:40'
labels: []
dependencies: []
references:
  - AOM.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/ardent-schemas/spec.md
  - openspec/specs/outline-browser/spec.md
type: feature
ordinal: 63000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The `inherit-value` flag only says whether an entity inherits a value. A local list normally replaces the inherited
list, but `⁘system.root.commands` collects commands from several ancestors. TASK-61 needs the same rule for
`⁘system.tag.requires`. Let the property declaration specify how to combine values.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 `⁘system.property.inheritance` replaces `inherit-value`. The Inspector shows `none`, `replace` or `union`.
- [ ] #2 `none` ignores prototype values and keeps local values and applicable defaults available.
- [ ] #3 `replace` keeps the lookup order. A local value replaces the inherited value, including a whole list.
- [ ] #4 `union` includes each local or inherited item once across all paths through `base` and `tags`.
- [ ] #5 Editing a union changes only local items. Inherited items remain visible and cannot be removed locally.
- [ ] #6 Ardent rejects `union` on a scalar property and identifies the declaration.
- [ ] #7 `⁘system.root.commands` uses `union`. Each command appears once and still needs its underlying action.
- [ ] #8 For ordinary properties, `false` maps to `none`. `true` or an omitted `inherit-value` maps to `replace`.
- [ ] #9 Tests cover shared ancestors, local edits, sync and reopen. Document how to update old declarations.
- [ ] #10 With `replace`, clearing an optional property keeps it unset through ancestor edits, sync and reopen.
- [ ] #11 With `replace`, a separate action removes a local value or local absence and restores inheritance.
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
