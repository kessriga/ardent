---
id: TASK-63
title: Let properties declare how they inherit values
status: Done
assignee:
  - '@codex'
created_date: '2026-12-16 11:06'
updated_date: '2026-12-16 22:36'
labels: []
dependencies: []
references:
  - AOM.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/ardent-schemas/spec.md
  - openspec/specs/outline-browser/spec.md
  - openspec/specs/computed-node-properties/spec.md
  - openspec/changes/archive/2026-12-17-task-63-property-inheritance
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
- [x] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [x] #4 OpenSpec change archived in the same PR when the task has one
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

The full suite exposed a test that treated saving an inherited formula as a no-op. The revised test verifies that
explicitly saving `replace(this)` creates a local override, rejects stale saves and preserves the file when the same
local formula is saved again.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Properties now preserve local contributions when a formula combines inherited values. The Inspector shows both the local
input and the result. Terminal checks confirmed that rejected restores preserve both the displayed and stored value and
that both README calculation examples yield 9.

At the maintainer’s request, Codex ran `just check-fast` and the full `just check` after the last fix on 2026-12-17.
Both passed. The full run passed formatting, Clippy, the workspace build, 1,488 Rust tests and 11 recipe tests. Rust
marked 25 tests ignored. The guest release build, 217 guest tests and 3 packaging tests also passed. Synced four specs
and archived the change in PR #88. All 19 checks in `openspec validate --all --strict` passed after archival.
<!-- SECTION:FINAL_SUMMARY:END -->
