---
id: TASK-57
title: Move Rust declarations across crates in a Cargo workspace
status: To Do
assignee: []
created_date: '2026-12-15 09:33'
updated_date: '2026-12-15 22:36'
labels: []
dependencies:
  - TASK-38
  - TASK-59
references:
  - TASK-41
type: feature
ordinal: 57000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Moving a declaration to a different crate can change which dependencies each crate needs and which items callers can
access. Extend Rust Move across crates in one Cargo workspace for the module-level declarations supported by TASK-38.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The outline and agent list eligible destinations in other workspace crates and reject invalid direct requests.
- [ ] #2 Update affected callers, imports and dependency paths across the workspace. Preserve unrelated uses.
- [ ] #3 Show required Cargo manifest edits and visibility changes with the source edits before approval.
- [ ] #4 Reject dependency cycles, inaccessible dependencies and unauthorized edits before writing any file.
- [ ] #5 Warn about external callers when a public path changes. Do not silently add a compatibility re-export.
- [ ] #6 Apply and recover the approved edits together. Sync returns the new node path in the destination crate.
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
