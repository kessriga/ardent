---
id: TASK-39
title: Prepare and review plugin workspace edits across files and dependent actions
status: Done
assignee:
  - '@codex'
created_date: '2026-12-02 22:45'
updated_date: '2026-12-11 03:24'
labels: []
milestone: m-4
dependencies:
  - TASK-36
references:
  - TASK-33
  - openspec/changes/archive/2026-12-11-task-39-workspace-edits
type: feature
ordinal: 39000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A semantic rename can change a declaration and dozens of callers. Readers need to see the affected locations before
approval and know what reached disk. Give plugins a shared action interface for describing, discovering and preparing
changes against a project snapshot. Use a Rust language-server rename as the multi-file example.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Create, set and semantic rename share action IDs, typed arguments, addressable results and preparation.
- [x] #2 Preparation returns revision-bound workspace edits without changing source.
- [x] #3 Show every replacement by file and enclosing node. Use line locations for files without an outline.
- [x] #4 Preview dependent actions on the projected workspace using the actual results of earlier steps.
- [x] #5 Apply only approved edits within each action’s write permissions. A stale revision requires a new preview.

- [x] #6 Report applied, skipped and failed edits. Test recovery from a partial write and preserve unrelated changes.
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
Follow openspec/changes/archive/2026-12-11-task-39-workspace-edits/tasks.md. Adapt the shared action contract and
structural previews, bind workspace edits to project and resolution revisions, integrate both review paths, and verify
publication and recovery.

Resolve all five PR review findings. Enforce action membership through owner declarations, write recovery records
through private staging, use projected sources for reference choices, allow the approving user to abandon pending writes
with source preserved, report changed inputs, and keep recovery records out of Git in new and existing projects.
Exercise each path before requesting the maintainer gate.

Resolve the second review findings. Preserve editor undos and concurrent saves during recovery, stage Git metadata under
the cache, validate rename ranges against a separate resolution of the selected declaration, and check structural grants
before plan publication. Keep type-granted actions available when unrelated tag assignments are stale. Exercise each
case and rerun the fast gate.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The outline and hosted agent review the same prepared replacements. The deterministic Rust provider exercises
declaration and caller edits, projected plans, and stale approvals. The maintainer approved the private
`.ardent/.pending-workspace-edit.yaml` record. Recovery checks the project and user approval before resuming the exact
remaining writes.

Verification passed with just check-fast and openspec validate --all --strict (17 items). Restart tests cover every
publication boundary, a preserved conflicting caller, rejection of a modified or copied approval, and a second sync that
leaves published timestamps intact. The maintainer will run just check before the OpenSpec archive and task closure.

All five PR review fixes passed just check-fast on macOS. Tests cover revoked workspace grants, reference choices for
renamed nodes and their tag-defined children, private recovery records, Git staging in new and existing projects, and
owner-only abandonment that preserves source changes. Strict OpenSpec validation passed all 17 items. The Windows
permissions regression awaits a Windows run. The maintainer will run just check after these fixes.

The second review fixed all six findings. The host now checks proposed rename ranges against a separately registered
resolver, rechecks structural grants before publishing a plan, and preserves independent grants when a tag assignment is
stale. Workspace publication uses checked file exchange and records per-file progress in the approving account. Recovery
tests cover an undo, a competing save, interruptions before and after exchange, and older approvals. Git ignore
migrations stage under the project cache. The final just check-fast run passed on macOS, including all hosted-plan
tests, and all 17 OpenSpec items passed strict validation. The maintainer full gate remains open.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The outline and hosted agent show the same replacements before approval. Dependent actions use the projected workspace.
Interrupted edits resume after checking the original approval and preserve intervening changes.

The maintainer delegated the final macOS run. After updating the browser test for the replacement preview,
`just check-fast` and `just check` passed on commit 53c57da. The full gate passed formatting, Clippy, 1,164 Rust tests,
the workspace build and all 11 recipe tests. Two helper tests run through parent tests. The four main specs include the
archived change.
<!-- SECTION:FINAL_SUMMARY:END -->
