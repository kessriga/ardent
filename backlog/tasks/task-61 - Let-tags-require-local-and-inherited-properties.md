---
id: TASK-61
title: Let tags require local and inherited properties
status: Done
assignee:
  - '@codex'
created_date: '2026-12-16 10:44'
updated_date: '2026-12-17 10:42'
labels: []
dependencies:
  - TASK-62
  - TASK-63
references:
  - TASK-60
  - AOM.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/ardent-schemas/spec.md
  - openspec/specs/outline-browser/spec.md
  - wit/format.wit
  - openspec/specs/computed-node-properties/spec.md
  - openspec/specs/source-actions/spec.md
  - openspec/changes/archive/2026-12-17-task-61-tag-requirements
type: feature
ordinal: 61000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A property can be optional in one context and required in another. In TASK-60, a one-off task can omit its due date. A
recurring task needs the same date before it can advance its schedule. Today the property declaration sets one rule for
every use.

Move that choice to the tag with `⁘system.tag.requires`. Retire `⁘system.property.required`. Keep the existing rules for
action arguments, tag applications and fields of composite values. TASK-60 owns the task plugin and scheduling behavior.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A tag can require local or inherited properties by qualified name in `requires`.
- [x] #2 Ardent rejects an unavailable property reference and names the tag and property.
- [x] #3 `requires` uses `union` across `base` and `tags`. Descendants cannot drop inherited requirements.
- [x] #4 Test that `#task.recurring` requires `⁘task.task.due` while `#task.task` alone leaves it optional.
- [x] #5 On creation or tag assignment, prompt once per missing required value across all paths. Prefill valid defaults.
- [x] #6 Valid local, inherited and derived values need no prompt. Canceling leaves the node and its views unchanged.
- [x] #7 Edits cannot clear a required value. Lifting the last requirement preserves the value and allows clearing it.
- [x] #8 The Inspector distinguishes local and inherited requirements and names every tag that requires the property.
- [x] #9 Built-in, plugin and project requirements still apply. Docs explain how to update old declarations.
- [x] #10 The property editor and saved property declarations no longer use the per-property `required` flag.
- [x] #11 Adding a requirement to a tag fills missing values on existing nodes with a valid property or type default.
- [x] #12 Save a valid default locally on 100 nodes without prompting. Preserve all existing valid values.
- [x] #13 For an absent or invalid default, ask once per property for a replacement valid for all affected nodes.
- [x] #14 Canceling or invalid input leaves declarations and values intact. Saved edits survive sync and reopen.
- [x] #15 Mark required properties with `*` in the property list and inline. Remove the mark with the last requirement.
- [x] #16 Change the default from 5 to 7. After sync and reopen, 100 nodes that received 5 keep it. New drafts offer 7.
- [x] #17 Only the local list is editable. The formula of `⁘system.tag.requires` stays fixed at `union(this)`.
- [x] #18 Reject required formulas that read optional properties, even indirectly, when declarations change.
- [x] #19 Each initialized node owns its value through provider edits and can restore valid inheritance independently.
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
1. Specify requirements, formula checks and initialization. Review storage and migration before implementation.
2. Apply the reviewed change with tests for inheritance, creation, edits and persistence.
3. Verify the behavior, update documentation and archive the change after the final checks.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The Inspector edits the local requires list and shows all contributors. The two-file test initialized 100 nodes at 5,
changed the default to 7 and the provider to 9, then restored inheritance on one node. Each value lives in its node’s
tag view. A separate creation test checks that new drafts offer 7.

Formula checks follow qualified input paths through inherited rules, templates and conditional branches. Preview tests
cover tag assignment and derived results. Migration tests cover tag definitions, extensions, node-local declarations and
renames.

Passed just check-fast with RUST_TEST_THREADS=4 after the last code fix. The sync regression test verifies a cache hit
on unchanged declarations and a rejection after an invalid formula edit. Markdown formatting and strict OpenSpec
validation passed. The maintainer will run just check before the archive and final summary.

Review fixes planned for PR #89. Resolve requirements and formulas for each actual receiver. Check effective values
before initializing or removing providers. Share candidate loading and typed validation across assignment, creation and
sync. Cover optional applications, both project sections and legacy renames in tests. Correct the editor instructions
and rerun the fast and documentation checks.

Addressed the PR #89 review. The inspector, tag and node drafts, edits and sync now check the requirements of each node
with its actual tags. Drafts evaluate prerequisites before asking for local input. Edits preserve valid results and
reject the loss of a required value. An external edit that leaves a value missing produces a warning on each sync
without creating a local field or blocking unrelated tag deletion.

The final review run of just check-fast with RUST_TEST_THREADS=4 passed 1,143 Rust tests and the install recipe test.
The Rust harness marked 25 tests ignored. Strict OpenSpec validation passed all 20 items. The maintainer will run just
check before the archive and final summary.

Second review plan for PR #89, in order. Validate node-local formulas, check tag combinations before writing files,
distinguish calculation errors from missing inputs, check child defaults on assignment, validate calculated strings by
their result, cache repeat warnings, then share the view entry lookup. Cover each case with regression tests and rerun
the fast checks.

Addressed all seven findings from the second review. Sync checks node-local formulas and tag combinations before writing
views. Preview and bulk initialization report calculation errors. Parent tag edits protect child defaults, and required
strings use the formula result. Validation shares one lookup for live entries. An unchanged sync replayed 100 warnings
in 18–20 ms in a local debug build.

RUST_TEST_THREADS=3 just check-fast passed 1,151 Rust tests and the install recipe test. The Rust harness ignored 25
tests. Strict OpenSpec validation passed all 20 items. The maintainer will run just check before the archive and final
summary.

Third review plan for PR #89. Check required calculations when child defaults change, bind local property names
consistently in validation and evaluation, then document and test sync outcomes for absent, empty and explicitly cleared
values. Run the fast checks and verify the docs.

Third review fixes for PR #89. Parent tag edits reject new failures in required child calculations and allow unrelated
existing errors. Local formulas use the same property names during validation and evaluation. The README and sync tests
distinguish absent, empty and explicitly cleared values.

Three Rust rename tests timed out on a busy machine. RUST_TEST_THREADS=1 just check-fast then passed all 1,152 selected
Rust tests and the install recipe test. The harness marked 25 tests ignored. Strict OpenSpec validation passed all 20
items. The maintainer will run just check before the archive and final summary.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Tags now list required properties in `requires`. The Inspector shows each contributor and marks required properties with
`*`. Ardent rejects required formulas that read optional properties before saving a declaration. When a tag gains a
requirement, Ardent keeps valid values and saves each missing value on its node. The two-file test confirmed that 100
initialized priorities stayed at 5 after the default changed to 7 and a provider supplied 9.

The maintainer delegated the full run. After the last fix, `RUST_TEST_THREADS=2 just check` passed on `cf0acfc9`.
Formatting, Clippy, the workspace build, 1,520 Rust tests and all 11 recipe tests passed. The Rust harness marked 25
subprocess cases ignored. All 75 browser tests and 138 sync tests passed.

Synced five specs and archived the change in PR #89. All 19 checks in `openspec validate --all --strict` passed after
archival.
<!-- SECTION:FINAL_SUMMARY:END -->
