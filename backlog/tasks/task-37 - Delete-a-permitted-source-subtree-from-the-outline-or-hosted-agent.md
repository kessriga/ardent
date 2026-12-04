---
id: TASK-37
title: Delete a permitted source subtree from the outline or hosted agent
status: Done
assignee:
  - '@codex'
created_date: '2026-12-02 17:01'
updated_date: '2026-12-04 21:48'
labels: []
milestone: m-4
dependencies:
  - TASK-36
references:
  - decision-12
  - TASK-31
  - TASK-33
  - openspec/changes/archive/2026-12-05-task-37-delete-subtree
type: feature
ordinal: 37000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A reader or hosted agent can remove any source subtree that its format plugin can delete atomically. Every node type
inherits delete-node from #root. Both bundled plugins support it. An annotated Rust function, an impl with methods and a
Markdown section with a nested heading exercise the contract. Preserve unrelated bytes and leave repairs to remaining
references to the user or agent.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Both callers discover a zero-argument delete action only for a granted subtree the format plugin can remove.
- [x] #2 Discovery names the subtree scope. The outline requests confirmation. Cancelling leaves the file intact.
- [x] #3 An agent can submit a complete delete request without an interactive prompt.
- [x] #4 Deletion removes the full plugin-defined extent and required separators while preserving unrelated bytes.
- [x] #5 Before writing, Ardent rescans the candidate and checks the removal, source revision, grants and format.
- [x] #6 Ardent rejects file roots, stale or denied targets, invalid candidates and extra arguments without writing.
- [x] #7 After sync both callers receive the surviving parent’s node path and the outline selects that parent.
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
Implement the inherited delete action for atomically removable source subtrees in both bundled format plugins. Follow
the linked OpenSpec checklist for host validation, outline confirmation, hosted plan execution and verification.

Finish PR review. Represent Rust attributes and doc comments as ordered children of their owner, with ordinary comments
inside the owner only between its first annotation and declaration. Preserve quoted Markdown peer bytes, support
deletion of a lone where predicate, select the surviving parent after hosted deletion, and make d target the current
selection after a prior deletion completes. Verify through guest and CLI tests, then push the review fixes to PR 54.

Address the second PR review. Preserve the blank line after the final Markdown list item, allow a surviving where clause
to shed an untouched comment from its preview, and restore the empty-node visibility preference as soon as selection
leaves the deletion parent. Verify the packaged CLI and outline navigation before pushing.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Implemented inherited subtree deletion for Rust and Markdown in the outline, CLI and hosted agent. The final
implementation passed just check-fast (89 core, 157 outline and 34 CLI integration tests), the guest workspace and
packaging tests, and strict OpenSpec validation. The maintainer will run just check before the change is archived and
the task is closed.

The outline now binds d to outline.delete. It checks the selected node and opens the same confirmation as the action
picker. After this change just check-fast passed all 280 tests.

The outline, CLI and hosted agent now use create-node, delete-node and set-contents. The CLI accepts the earlier verbs,
and existing grants and disabled-actions entries still apply. The plugin interface and outline shortcuts remain
compatible. All 280 fast tests passed after the rename.

PR 54 now exposes Rust attributes and doc comments as children of their owner. Deleting the owner removes intervening
ordinary comments. Deleting an annotation preserves those comments. The review also fixed quoted Markdown list
boundaries, deletion of a sole Rust where predicate, hosted parent selection and repeated use of d. The fast gate passed
all 286 tests using the committed example fixtures. The local gauge example omits the method that one integration test
opens. Guest and packaging tests and strict OpenSpec validation passed. The full just check remains for the maintainer.

The second review fixes preserve paragraph separators when deleting the final item of a plain, indented, nested or
quoted Markdown list. Removing a sole Rust where predicate preserves preceding block and line comments. The outline
hides an empty deletion parent as soon as selection leaves it. All 288 fast tests passed with the committed examples,
along with the guest and packaging suites and strict OpenSpec validation. The maintainer’s full gate remains pending.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Added atomic subtree deletion for Rust and Markdown through the outline, CLI and hosted agent. The grant is inherited
from #root. Pressing d in the outline asks for confirmation. After deletion, callers receive the surviving parent. Rust
attributes and doc comments are children of their owner. The CLI advertises create-node, delete-node and set-contents
and accepts the earlier spellings.

The maintainer delegated the final just check. It passed on the committed examples after the last browser test fix,
including formatting, Clippy, 637 Rust tests, the workspace build and 11 recipe tests. All 288 fast tests, 114 guest
tests and 2 packaging tests passed. Both bundled plugins matched their release artifacts. The OpenSpec change was
archived in PR #54.
<!-- SECTION:FINAL_SUMMARY:END -->
