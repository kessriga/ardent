---
id: TASK-56
title: Move Rust modules and their source files within a crate
status: To Do
assignee: []
created_date: '2026-12-15 09:33'
labels: []
dependencies:
  - TASK-38
references:
  - TASK-41
type: feature
ordinal: 56000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Moving a module changes the paths of its descendants. When the module lives in a separate file, moving only its
declaration can disconnect the module from its source. Extend Rust Move to relocate inline and file-backed modules
within a crate.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The outline and agent offer eligible module parents and reject destinations inside the selected subtree.
- [ ] #2 Move an inline module with its descendants, documentation and attributes.
- [ ] #3 Keep file-backed modules and nested files connected to their declarations at the destination.
- [ ] #4 Update imports, relative paths and callers. Preserve unrelated files and reject occupied destinations.
- [ ] #5 Preview file moves and text edits together. Recovery finishes matching writes once and preserves conflicts.
- [ ] #6 Sync returns the new module path and preserves the moved descendants’ view entries and references.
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
