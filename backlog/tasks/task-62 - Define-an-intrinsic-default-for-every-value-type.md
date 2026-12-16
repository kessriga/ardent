---
id: TASK-62
title: Define an intrinsic default for every value type
status: Done
assignee:
  - '@codex'
created_date: '2026-12-16 11:05'
updated_date: '2026-12-16 16:26'
labels: []
dependencies: []
references:
  - AOM.md
  - openspec/specs/plugin-value-types/spec.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/outline-browser/spec.md
  - openspec/changes/archive/2026-12-16-task-62-intrinsic-defaults
type: feature
ordinal: 62000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
When a tag starts requiring a property, a project may already have hundreds of nodes without a value. Ardent needs a
consistent starting value for each type, including types that plugins supply. TASK-61 covers when to prompt the reader
and how to apply a new requirement to existing nodes.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Each built-in and plugin type defines a fixed intrinsic default. It may be absence. Readers cannot change it.
- [x] #2 Boolean defaults to `false`, numbers to zero, String to `""`, List to `[]` and Reference to no target.
- [x] #3 Document and test each composite default. Range defaults to `0..0` and `datetime.DateTime` to no date.
- [x] #4 A property can specify its own default. It takes precedence without changing the type or other properties.
- [x] #5 Assigning a tag leaves missing optional properties unset. A default never replaces an existing value.
- [x] #6 Reject out-of-range intrinsic zero at use and absence for a required Reference or `datetime.DateTime`.
- [x] #7 After sync and reopen, distinguish an unset property from a saved `false`, `0`, `""` or `[]`.
- [x] #8 Reject invalid explicit defaults when saving the property declaration. Keep the previous declaration intact.
- [x] #9 `x` (`@unset-value`) clears writable optional values without applying defaults. Block it on required rows.
- [x] #10 Test every built-in default in AOM.md. Test plugins that supply a value and plugins that declare absence.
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
1. Separate typed default resolution from ordinary lookup and creation preview. Test the built-in catalog.
2. Load and validate plugin defaults and rebuild the datetime guest.
3. Store and edit typed defaults. Check constraints and Reference tracking.
4. Clear optional values through their owning writers and test persistence.
5. Verify and finalize the change as listed in openspec/changes/archive/2026-12-16-task-62-intrinsic-defaults/tasks.md.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Implemented typed defaults and Inspector editing in PR #87. Clearing an optional value now uses the owning writer.
RUST_TEST_THREADS=2 just check-fast passed, including stale edits, date validation, reference moves and cache rebuilds.
Guest tests and packaging tests passed. The maintainer’s full just check and OpenSpec archive remain open.

Review plan: reject stale default edits, preserve authored files on validation errors, check requested defaults against
live targets and providers, and invalidate cached checks when providers change. Cover these paths, child overrides, and
empty values with regression tests. Run the fast gate after the fixes.

Fixed all eleven review findings. Default edits now recheck the declaration, and sync leaves files with invalid defaults
unchanged. Requests check live providers and reference targets. The fast gate now covers child overrides, cancellation,
stale edits and reopening a provider with a fixed date. RUST_TEST_THREADS=2 just check-fast passed with 47 browser tests
and 84 sync tests. Guest and packaging tests passed. The maintainer’s full just check and the OpenSpec archive remain
open.

Second review plan: protect typed tag edits and empty dates, recheck defaults when constraints change, and preserve
files during partial sync. Keep default failures typed, simplify the declaration and reference writers, and cover each
failure with a regression test.

Fixed all 14 findings from the second review. Saves now reject stale tag edits and empty dates, and changes to
constraints recheck retained defaults. Sync validates defaults on orphaned entries and defers repairs when it cannot
check targets. Default errors identify the property and failed constraint. The final RUST_TEST_THREADS=2 just check-fast
passed with 318 CLI tests, 47 browser tests and 86 sync tests. Direct CLI checks confirmed that failed validation and
incomplete sync preserved the original files. The maintainer’s full just check and the OpenSpec archive remain open.

Third review plan. Recheck provider availability before clearing and validate saved plugin values before copying them.
Defer repairs for unverifiable targets. Distinguish missing lists from empty ones and show the fields of explicit plugin
defaults. Simplify the validation paths and test each failure before running the fast gate.

Fixed all five behavior issues and six standards findings from the third review. Clears recheck provider availability.
Sync and inheritance changes check saved dates. Sync defers reference repairs until it can verify the target. The
Inspector distinguishes cleared lists from empty lists and shows the fields of explicit DateTime defaults. Shared
declaration checks and clearer errors keep the property and type names together.

RUST_TEST_THREADS=2 just check-fast passed with 321 CLI tests, 47 browser tests and 87 sync tests. Earlier browser runs
timed out in creation and rename tests. All passed together on retry without changing the assertions or timeouts. Direct
CLI checks confirmed that invalid dates and unverifiable reference defaults preserve authored files and that repairs
resume when the target is valid. The maintainer’s full just check and the OpenSpec archive remain open.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Each type now has a fixed default, which may be absence. A property's explicit default takes precedence when requested.
Clearing an optional value leaves it unset through sync and reopen. Required values cannot be cleared.

At the maintainer's request, I ran `RUST_TEST_THREADS=2 just check` after the last fix on e783d07e. Formatting, Clippy,
the build, 1,479 workspace tests and 11 recipe tests passed. Cargo marked 25 subprocess entry points as ignored. All 216
guest tests and 3 packaging tests also passed.

Synced four specs and archived the change in PR #87. All 19 strict OpenSpec checks passed after archiving.
<!-- SECTION:FINAL_SUMMARY:END -->
