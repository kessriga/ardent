---
id: TASK-59
title: Navigate Cargo workspaces and review dependency edits with a Cargo plugin
status: To Do
assignee: []
created_date: '2026-12-15 22:36'
labels: []
dependencies: []
references:
  - TASK-57
  - TASK-38
  - guests/README.md
type: feature
ordinal: 59000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Rust projects can span several packages with dependencies inherited from the workspace or imported under different
names. Readers need to see how packages and targets relate. A refactoring that crosses crate boundaries also needs to
check whether a proposed dependency change is legal before any files change.

Keep Rust declaration moves under Rust Move. The Cargo plugin handles project relationships and manifest edits. Leave
the choice of TOML editing support open until the Cargo design is reviewed.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Navigate workspace members, packages, targets and local dependencies, including renamed and inherited ones.
- [ ] #2 Identify which targets own a source file and report ambiguous ownership or missing project information.
- [ ] #3 Preview required dependency changes in the affected Cargo manifests and explain why each change is needed.
- [ ] #4 Reject dependency cycles, unresolved changes and unauthorized manifest edits before writing any file.
- [ ] #5 Review, approve and recover manifest edits together with source edits in a single refactoring.
- [ ] #6 An approved dependency edit preserves comments and unrelated manifest content.
- [ ] #7 Test single-package and multi-package projects, a rejected cycle and an approved local dependency edit.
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
