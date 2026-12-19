---
id: TASK-66
title: Decide how Ardent validates CEL formulas
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-18 01:14'
updated_date: '2026-12-19 14:14'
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
  - >-
    backlog/decisions/decision-13 -
    Check-CEL-types-and-dependencies-in-the-computed-guest.md
  - spikes/task-66/measure.py
documentation:
  - backlog/docs/doc-3 - Ardent-architecture-migration-plan.md
  - backlog/docs/doc-4 - Ardent-architecture-analysis.md
  - backlog/docs/doc-5 - CEL-validation-measurements-for-TASK-66.md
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
- [x] #1 One corpus covers project and plugin formulas, nested collections and comprehensions over empty inputs.
- [x] #2 Tests cover typed selectors, optional reads, dynamic lookups, effects and type errors.
- [x] #3 Compare current and consolidated checks with viable maintained checkers. Explain exclusions.
- [x] #4 Record inferred reads, declaration errors, runtime failures and support for provider signatures.
- [x] #5 Reproduce WebAssembly limits, build targets, package sizes and timings for viable options.
- [ ] #6 An accepted decision assigns static and runtime checks and records compatibility limits and a fallback.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [x] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Compare project and plugin formulas with empty and populated inputs using the shipped guest and a rebuild.
2. Run consolidated inference and maintained checkers against the same expressions, types and provider signatures.
3. Measure WebAssembly limits, size and timing. Keep prototypes under spikes/task-66.
4. Record findings in DOC-5 and propose a decision for review before TASK-68.
5. Reproduce the review failures, repair the adapters and measurement code, expand the corpus and repeat the comparison.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
All five variants accepted the 50 valid cases in the 88-case corpus. The shipped CLI rejected 30 of 38 invalid
declarations. With consolidated inference it rejected 31. With either cel-core checker it rejected 36. The direct guest
check flagged 32, including two property result type errors the CLI missed. The host alone rejected six cases. DOC-5
records the measurements and the rename gap.

The review fixes cover both forms of size, generic only(), intrinsic name aliases and multiline formulas. The probe
records declaration, guest compilation and call diagnostics separately. It verifies every timed result. Decision 13
proposes upstream cel-core with the current interpreter. TASK-68 must surface the two property diagnostics during
declaration checks.

The spike changes no shipped behavior, command or file format. README and the specifications still describe the product.
No OpenSpec change applies. The manual full suite and acceptance of Decision 13 remain open.
<!-- SECTION:NOTES:END -->
