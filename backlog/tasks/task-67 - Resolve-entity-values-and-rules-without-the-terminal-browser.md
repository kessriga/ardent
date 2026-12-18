---
id: TASK-67
title: Resolve entity values and rules without the terminal browser
status: To Do
assignee: []
created_date: '2026-12-18 01:14'
updated_date: '2026-12-18 01:18'
labels: []
dependencies:
  - TASK-40
  - TASK-64
references:
  - AOM.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/computed-node-properties/spec.md
  - openspec/specs/outline-browser/spec.md
  - openspec/specs/sync/spec.md
documentation:
  - backlog/docs/doc-3 - Ardent-architecture-migration-plan.md
  - backlog/docs/doc-4 - Ardent-architecture-analysis.md
type: task
ordinal: 67000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Sync and action checks construct terminal documents to read effective values. Property rows, display text and separate
tag projections can give different answers for the same declaration. Give the Inspector, sync and headless callers a
shared source of typed values and diagnostics. Keep reusable inheritance in TASK-40.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Headless evaluation resolves nodes and tags without a terminal document, CLI report or filesystem scan.
- [ ] #2 A shared crate supplies the Inspector, sync and rules with the same typed values, origins and errors.
- [ ] #3 Tests cover scoped names, tag metadata, overrides, ordered children and computed descendants.
- [ ] #4 Omission and explicit clears differ. Failed providers and absent values produce distinct results.
- [ ] #5 Empty text, zero, false and empty lists remain present. Display changes leave rule results unchanged.
- [ ] #6 Requirements and invariants reuse one resolved state per file and revision in a sync pass.
- [ ] #7 Compare full and incremental results, evaluation counts and timings on the TASK-64 fixtures.
- [ ] #8 The fast review gate runs the new crate's tests.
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
