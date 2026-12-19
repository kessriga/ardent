---
id: TASK-66
title: Decide how Ardent validates CEL formulas
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-18 01:14'
updated_date: '2026-12-19 12:09'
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
1. Freeze one corpus of project and plugin expressions. Exercise the current declaration checks and the shipped
   WebAssembly evaluator with empty and populated inputs.
2. Compare a consolidated analysis and viable maintained checkers on the same expressions, types, reads and provider
   signatures. Record exclusions.
3. Measure build targets, sizes, timing and limits. Keep all prototypes under spikes/task-66.
4. Publish the evidence in a Backlog document and propose a decision for maintainer review before TASK-68.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The 54 cases in spikes/task-66 ran through five WebAssembly guests. The shipped checks missed four invalid declarations.
Consolidated inference missed three. Both cel-core adapters caught all 26 and accepted all 28 valid declarations. DOC-5
records the measurements, the rename gap and how to rerun the comparison. Decision 13 proposes upstream cel-core for
type checking and retains the current interpreter. Awaiting maintainer acceptance before TASK-68.

The spike changes no shipped behavior, command or file format. README and the specifications still describe the product.
No OpenSpec change applies. The manual full suite and acceptance of Decision 13 remain open.
<!-- SECTION:NOTES:END -->
