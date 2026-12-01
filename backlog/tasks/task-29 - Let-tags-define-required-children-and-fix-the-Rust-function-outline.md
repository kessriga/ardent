---
id: TASK-29
title: Let tags define required children and fix the Rust function outline
status: In Progress
assignee:
  - '@codex'
created_date: '2026-11-30 22:14'
updated_date: '2026-12-01 12:31'
labels: []
dependencies:
  - TASK-28
references:
  - openspec/changes/archive/2026-12-01-task-29-tag-defined-children
type: feature
ordinal: 29000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Tags can supply named direct children and properties. Each tag controls whether users can extend its own declarations.
The Rust format plugin supplies five named children on rust.fn. Other tags applied to a function can add their own
children and properties, including children with no corresponding Rust source.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Applying a tag supplies each named direct child, even when the child has no source.
- [x] #2 #tag declares independent Boolean properties allow-custom-children and allow-custom-properties.
- [x] #3 Each flag permits or rejects user additions of its kind to its own tag definition only.
- [x] #4 rust.fn sets both flags to false and contributes exactly five children, even on fn ping() {}.
- [x] #5 Rust groups are generic-params, params, return, where and body. Each previews its source or is empty.
- [x] #6 Applying #review can add a sixth child and a reviewer property without changing the Rust source.
- [x] #7 Examples demonstrate the composed function and use its new node paths.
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
Implement the linked OpenSpec tasks in order: extend tag definitions, update the format host and Rust scan, compose
project children and update examples, then run the project verification gate.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The Rust scanner currently puts individual generics, inputs, a written return and nested items directly under the
function. Moving them changes existing node paths. The proposal keeps source order and aligns scan, tag and property
indices. The maintainer confirmed that an applied project tag supplies a missing empty child, that both permissions
belong to the tag being extended, and that 0.0.0 can change paths with corresponding example updates.

The maintainer added a required where child between return and body so a local item inside a where clause has a
source-backed parent.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Each tag controls extensions to its own children and properties. The Rust plugin supplies five named function parts,
including an empty where child when the clause is absent. The tracked gauge example adds review and reviewer through a
separate tag. The fast gate passed all 160 tests. In the terminal, applying and removing the review tag changed the
computed count from zero to one and back. The maintainer’s manual run of just check is pending.
<!-- SECTION:FINAL_SUMMARY:END -->
