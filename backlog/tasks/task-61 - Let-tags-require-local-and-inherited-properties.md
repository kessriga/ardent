---
id: TASK-61
title: Let tags require local and inherited properties
status: To Do
assignee: []
created_date: '2026-12-16 10:44'
updated_date: '2026-12-16 10:51'
labels: []
dependencies: []
references:
  - TASK-60
  - AOM.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/ardent-schemas/spec.md
  - openspec/specs/outline-browser/spec.md
  - wit/format.wit
type: feature
ordinal: 61000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A property can be optional in one context and required in another. In TASK-60, a one-off task can omit its due date. A
recurring task needs the same date before it can advance its schedule. Today the property declaration sets one rule for
every use.

Move that choice to the tag with `⁘system.tag.requires`. Retire `⁘system.property.required`. Keep the existing rules for
action arguments, tag applications and fields of composite values. TASK-60 owns the task plugin and scheduling behavior.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A tag can require local or inherited properties by qualified name in `requires`.
- [ ] #2 Ardent rejects an unavailable property reference and names the tag and property.
- [ ] #3 Requirements accumulate through `base` and `tags`. Descendants cannot drop inherited requirements.
- [ ] #4 Test that `#task.recurring` requires `⁘task.task.due` while `#task.task` alone leaves it optional.
- [ ] #5 Creation and tag assignment ask once for each missing value, even across multiple inheritance paths.
- [ ] #6 Existing, inherited, default and derived values count. Canceling leaves the node and its views unchanged.
- [ ] #7 Edits cannot clear a required value. Lifting the last requirement preserves the value and allows clearing it.
- [ ] #8 The Inspector shows which tags require a property. Edits to requirements survive sync and reopen.
- [ ] #9 Built-in, plugin and project requirements still apply. Docs explain how to update old declarations.
- [ ] #10 The property editor and saved property declarations no longer use the per-property `required` flag.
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
