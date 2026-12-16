---
id: TASK-63
title: Let properties declare how they inherit values
status: In Progress
assignee:
  - '@codex'
created_date: '2026-12-16 11:06'
updated_date: '2026-12-16 20:23'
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
Implemented intrinsic value and formula, typed replacement and union, and independent restoration with r
(@restore-value). The CLI tests cover shared formulas across Markdown and Rust, legacy declarations, successful absence,
cycles and local lists after a cache rebuild. The WASI SDK 34 release build, 217 guest tests and 3 packaging tests
passed.

After review, just check-fast passed with the rebuilt evaluator and plugin packages. The regression tests cover scalar
union inherited through a type prototype, a node-local formula reading a stored view and clearing and restoring a local
formula. All 20 OpenSpec validations passed. The maintainer’s full just check and the OpenSpec archive remain pending.

Fixed the review findings. Restores check the candidate result and provider before writing. Tag and node formulas share
evaluation limits and validation. Tests cover typed dependencies, overlapping union contributions, Inspector ownership
and absence, rejected blank edits and legacy computations. Terminal checks confirmed that rejected restores preserve the
displayed and stored value. The final `just check-fast` run passed. It ran 1,118 Rust tests and the installation test,
and skipped 25 tests marked as ignored. The guest suite passed 217 tests and the packaging suite passed 3. All 20
OpenSpec validations passed.
<!-- SECTION:NOTES:END -->
