---
id: TASK-66
title: Decide how Ardent validates CEL formulas
status: Done
assignee:
  - '@codex'
created_date: '2026-12-18 01:14'
updated_date: '2026-12-19 15:13'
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
- [x] #6 An accepted decision assigns static and runtime checks and records compatibility limits and a fallback.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 The final summary records the verification results and the maintainer’s waiver of the full suite for TASK-66.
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
The shipped CLI rejected 30 of 38 invalid declarations. Consolidating inference raised that to 31. With either cel-core
checker, the CLI rejected 36 and the direct guest check flagged 32. Only the guest detected two property result type
errors. Only the host rejected six cases involving invariant inputs or required dependencies. All five variants accepted
all 50 valid cases.

DOC-5 records the comparison and a rename case where assembling a key from two strings bypasses the current guard.
TASK-68 must check real project schemas, surface the guest diagnostics on all properties and preserve resolved
references during renames.

The spike changes no shipped behavior, command or file format. README and the specifications still describe the product.
No OpenSpec change applies.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Accepted Decision 13. The computed guest will check Common Expression Language (CEL) types with upstream `cel-core` and
track dependencies. The existing `cel` interpreter will execute formulas. The host will enforce scope, required inputs
and permissions. TASK-68 will implement the decision.

The 88-case comparison passed twice across five WebAssembly components. Rustfmt, Clippy, Ruff and Markdown formatting
passed. Four live Rust tests failed with four test threads. All passed on retry with
`RUST_TEST_THREADS=2 just check-fast`. The maintainer waived `just check` for this spike, so the full suite was not run.
<!-- SECTION:FINAL_SUMMARY:END -->
