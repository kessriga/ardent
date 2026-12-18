---
id: TASK-66
title: Decide how Ardent validates CEL formulas
status: To Do
assignee: []
created_date: '2026-12-18 01:14'
updated_date: '2026-12-18 01:19'
labels: []
dependencies:
  - TASK-64
references:
  - AOM.md
  - openspec/specs/computed-node-properties/spec.md
  - wit/computed/computed.wit
  - >-
    backlog/decisions/decision-11 -
    Users-define-computed-node-properties-with-CEL.md
documentation:
  - backlog/docs/doc-3 - Ardent-architecture-migration-plan.md
  - backlog/docs/doc-4 - Ardent-architecture-analysis.md
type: spike
ordinal: 66000
---
## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Core, the CLI and the computed guest each interpret parts of Common Expression Language (CEL). A rule can pass one check
and fail another when an action finally supplies its arguments. Establish which component should own static checks and
dependency analysis while preserving the limits on plugin execution.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 One corpus covers project and plugin formulas, nested collections and comprehensions over empty inputs.
- [ ] #2 Tests cover typed selectors, optional reads, dynamic lookups, effects and type errors.
- [ ] #3 Compare current and consolidated checks with viable maintained checkers. Explain exclusions.
- [ ] #4 Record inferred reads, declaration errors, runtime failures and support for provider signatures.
- [ ] #5 Reproduce WebAssembly limits, build targets, package sizes and timings for viable options.
- [ ] #6 An accepted decision assigns static and runtime checks and records compatibility limits and a fallback.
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
