---
id: TASK-63
title: Let properties declare how they inherit values
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-16 11:06'
updated_date: '2026-12-16 21:28'
labels: []
dependencies: []
references:
  - AOM.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/ardent-schemas/spec.md
  - openspec/specs/outline-browser/spec.md
  - openspec/changes/task-63-property-inheritance
  - openspec/specs/computed-node-properties/spec.md
type: feature
ordinal: 63000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Let a property formula combine local and inherited values. Expose the local contribution through `this.value` and show
the effective value when reading the property. Use the same union rule for command references and, in TASK-61, required
properties.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The Inspector shows intrinsic `value` and `formula` rows and distinguishes local and effective values.
- [x] #2 `#system.property` supplies `replace(this)`. Formula lookup uses fixed replacement without recursion.
- [x] #3 Clearing the formula uses only the local value and keeps applicable defaults available.
- [x] #4 `replace(this)` preserves lookup order. A local list replaces the whole inherited list.
- [x] #5 `union(this)` shows each distinct typed item once across the receiver and all paths through `base` and `tags`.
- [x] #6 Union edits change only local contributions. Inherited items remain visible and cannot be removed locally.
- [x] #7 Ardent rejects union on a scalar and identifies the declaration.
- [x] #8 `⁘system.root.commands` uses `union(this)`. Each command appears once and still needs its action.
- [x] #9 Custom CEL formulas can read `this.value` and use both functions. Circular effective reads report an error.
- [x] #10 A successful `null` leaves the property unset without applying a default or changing local storage.
- [x] #11 With replacement a cleared optional value stays unset through ancestor edits and reopening.
- [x] #12 `@restore-value` removes a local value or explicit absence. It works independently on the formula.
- [x] #13 Formula changes preserve local contributions and take effect without confirmation.
- [x] #14 Legacy false clears the formula. Ordinary true or omission inherits replacement. Document migration.
- [x] #15 Tests cover shared ancestors and local edits through sync and reopen. Preserve existing computed expressions.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [ ] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Model intrinsic values and formulas and preserve legacy declarations.
2. Resolve typed contributions and command membership in core.
3. Extend CEL evaluation for local reads, typed lists, absence and cycle diagnostics.
4. Update the Inspector and writers. Test migration, sync and reopen with the OpenSpec scenarios.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Implemented intrinsic `value` and `formula`, typed replacement and union, and independent restoration with `r`
(`@restore-value`). Restores check the provider and the result before saving. Tag and node formulas share evaluation
limits and validation. Regression tests cover legacy declarations, typed dependencies, cycles, absence, overlapping list
contributions and local edits after reopening.

The WASI SDK 34 release build and `just check-fast` passed. The fast suite passed 1,118 Rust tests and the installation
test, with 25 Rust tests ignored. All 217 guest tests, 3 packaging tests and 20 OpenSpec validations passed. Terminal
checks confirmed that rejected restores preserve the displayed and stored value and that both README formula examples
yield 9. The maintainer’s full `just check` and the OpenSpec archive remain pending.
<!-- SECTION:NOTES:END -->
