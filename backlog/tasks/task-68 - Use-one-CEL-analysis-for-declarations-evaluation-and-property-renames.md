---
id: TASK-68
title: 'Use one CEL analysis for declarations, evaluation and property renames'
status: To Do
assignee: []
created_date: '2026-12-18 01:15'
updated_date: '2026-12-18 01:18'
labels: []
dependencies:
  - TASK-66
  - TASK-67
references:
  - AOM.md
  - openspec/specs/computed-node-properties/spec.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/plugin-value-types/spec.md
  - wit/computed/computed.wit
documentation:
  - backlog/docs/doc-3 - Ardent-architecture-migration-plan.md
  - backlog/docs/doc-4 - Ardent-architecture-analysis.md
type: task
ordinal: 68000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Property formulas and rules share a language but receive different inputs. Separate checks for names, argument types and
property reads can disagree, and a rename can remove a rule's protection. Apply the accepted CEL decision to every
consumer while preserving each consumer's result policy.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The investigation corpus passes through declaration loading, editing and execution.
- [ ] #2 Callers agree on static errors before invocation and share one analysis of types and dependencies.
- [ ] #3 Property formulas preserve local reads, inheritance, null results, cycle checks and required inputs.
- [ ] #4 Invariants allow optional guards and exclude time and arguments. Only Boolean true satisfies a rule.
- [ ] #5 Preconditions share a fresh clock per check and typed arguments. Only discovery may defer missing inputs.
- [ ] #6 A rename preserves references or identifies the blocking rule and leaves authored data unchanged.
- [ ] #7 Rename tests cover scoped and qualified names, selector literals and ambiguous dynamic reads.
- [ ] #8 Changes to scope, declarations, action signatures or providers invalidate incompatible analysis.
- [ ] #9 Host and guest tests reject effects, dynamic errors and exhausted budgets with the shipped evaluator.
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
