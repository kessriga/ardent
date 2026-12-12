---
id: TASK-32
title: Let plugins define property value types and operations for CEL
status: Done
assignee:
  - '@codex'
created_date: '2026-11-30 23:27'
updated_date: '2026-12-12 11:13'
labels: []
dependencies:
  - TASK-28
references:
  - TASK-26
  - TASK-33
  - openspec/changes/archive/2026-12-12-task-32-plugin-value-types
type: feature
ordinal: 32000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A property declaration needs a value type, such as String or Boolean. A node’s immutable `type` identifies its format
tag. A plugin should also be able to supply a value type and operations on its values. For example, a `datetime` plugin
could supply `DateTime` and operations to obtain the next and previous date.

Use the date example to settle the operation signatures, the meaning of stepping a date, and how a value is stored and
validated. Formulas written in Common Expression Language (CEL) should be able to use these operations before the
context menu exists. The command interface should later expose the same operations on a selected property.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A property can declare a built-in value type or the DateTime type supplied by the datetime plugin.
- [x] #2 A DateTime value survives saving and reopening. An invalid value produces a diagnostic.
- [x] #3 CEL can call both plugin operations on a DateTime property and use the returned values in a formula.
- [x] #4 Evaluating a date formula leaves the stored input unchanged.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Changed Markdown is formatted with rumdl
- [x] #2 README and specs match the new behavior
- [x] #3 OpenSpec change archived in the same PR when the task has one
- [x] #4 For code or input changes, record the maintainer’s passing just check after the last fix.
- [x] #5 For prose or planning changes alone, the documentation checks pass.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Define plugin value types and package the datetime provider.
2. Resolve manifest dependencies in init, sync and the browser. Bundle datetime and test existing installations.
3. Use DateTime for Markdown deadlines. Verify date entry, old values, missing providers and save and reopen behavior.
4. Expose both calendar operations to CEL. Verify leap days, bounded execution and preservation of stored input.
5. Check the examples and documentation, complete review and record the final verification before archive.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Verified typed dates and Booleans on Rust nodes, typed deadline edits, leap-day formulas, legacy text and missing
providers. A terminal check of fresh init and an upgraded project using the previous release view confirmed the same
leap-day result with unchanged source, config and stored entries. Jiff moved to the datetime guest. Core uses arrayvec
to retain qualified type names of up to 60 bytes.

Updated both lockfiles to Serde 1.0.230 and pin-project-lite 0.2.19 to replace yanked versions. Rebuilt all five bundled
WebAssembly plugins and the embedded evaluator. Ran the checks with one test thread to avoid contention for project
locks.

Addressed the review findings. Creation now checks required typed fields before writing source or tags. Sync resolves
dependencies after recovery, and browser startup accepts tags from implicit dependencies. Init checks the package
inventory under the project lock and reuses dependency results while the selection stays unchanged. Tests cover a
package removed during selection, missing provider labels, empty and ambiguous deadlines, and conflicts with built-in
formula functions.

After the second review, CEL reads typed values only when a formula requests them. A malformed or duplicate deadline on
another child no longer blocks the calculation. Raw view entries stay available. Sync flags unknown types even on unused
tags. Init and sync name the full dependency chain when a component fails.

Project updates and explicit refreshes verify dependencies before replacing the view. Tests cover interrupted user and
project updates, including recovery after clearing the cache. Terminal checks confirmed that cancelling init after a
dependency error left the project untouched and that the leap-day formulas preserved stored entries.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Ardent now resolves plugin dependencies in init, sync and the browser. The datetime plugin validates typed Markdown
deadlines and supplies nextDate and previousDate to Common Expression Language formulas. Date entry leaves time unset.
Both operations preserve an existing time and leave stored input unchanged.

The delegated just check passed on 2026-12-12 with RUST_TEST_THREADS=1 after the final test corrections. Formatting,
Clippy, the workspace build, 1,249 Rust tests and 11 recipe tests passed. Seven test helpers run through parent tests.
All 186 guest tests and both packaging tests passed. Terminal checks covered fresh init, upgrades, Vim editing, leap-day
calculations and reopening saved values.

Synced five specifications and archived the change. Strict OpenSpec validation passed before and after the archive.
<!-- SECTION:FINAL_SUMMARY:END -->
