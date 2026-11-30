---
id: TASK-23
title: Research how authors define computed node properties
status: Done
assignee:
  - '@codex'
created_date: '2026-11-28 12:12'
updated_date: '2026-11-30 09:21'
labels: []
dependencies: []
references:
  - >-
    backlog/decisions/decision-3 -
    Format-plugins-are-tree-sitter-grammars-with-outline-queries-and-view-plugins-are-WebAssembly-components.md
  - openspec/specs/ardent-schemas/spec.md
  - >-
    backlog/decisions/decision-11 -
    Users-define-computed-node-properties-with-CEL.md
type: spike
ordinal: 23000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Ardent already has a derived view plugin design. The open question is how an author defines a computed property, what
inputs it can read, and whether a dedicated expression language would help. Use the count of checked items beneath a
Markdown heading as a common example.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Compare a derived WebAssembly view plugin with at least one expression or query language. Cite primary sources.
- [x] #2 Show how to define the same checkbox count in each and when the value updates after a checkbox changes.
- [x] #3 Compare available inputs, missing values, evaluation errors and execution limits for each option.
- [x] #4 Identify which parts of the derived view interface and cache each option can reuse and what it would change.
- [x] #5 Record the trade-offs, recommendation and open questions in a Backlog decision for review.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Verification gate passes: cargo fmt --check / cargo clippy --all-targets -- -D warnings / cargo test
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [x] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Compare CEL and the proposed derived view plugin on the same outline.
2. Record the language choice, refresh rules, errors and limits in a Backlog decision.
3. File the implementation task and verify the research records.
<!-- SECTION:PLAN:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decision 11 records the choice of CEL and compares it with a derived WebAssembly view plugin. A standalone Rust check
using cel 0.15.1 verified both heading counts after a stored deadline edit and a source checkbox edit, plus empty input
and error handling. TASK-26 tracks the implementation. The project documentation gate applies to these Backlog-only
changes. The records passed Markdown formatting and CLI readback. The legacy Cargo checklist item is inapplicable.
<!-- SECTION:FINAL_SUMMARY:END -->
