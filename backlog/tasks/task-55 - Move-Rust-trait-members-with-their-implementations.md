---
id: TASK-55
title: Move Rust trait members with their implementations
status: To Do
assignee: []
created_date: '2026-12-15 09:33'
labels: []
dependencies:
  - TASK-38
references:
  - TASK-41
type: feature
ordinal: 55000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Moving a trait method, associated type or constant can leave implementations incomplete or change which member a use
resolves to. Extend Rust Move to keep the declaration, implementations and uses consistent when moving a member between
compatible traits in the same crate.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The outline and agent show eligible destination traits and identify every affected implementation.
- [ ] #2 Move required members and matching implementations together. Preserve defaults and explicit overrides.
- [ ] #3 Update trait imports and qualified uses while preserving references to unrelated members with the same name.
- [ ] #4 Reject incomplete or ambiguous moves, including a missing target implementation or a conflicting member.
- [ ] #5 Review the whole change together. A denied edit to any affected implementation leaves all files intact.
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
