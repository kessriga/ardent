---
id: TASK-42
title: 'Inspect actions as #action and choose permitted properties and node types'
status: Done
assignee:
  - '@codex'
created_date: '2026-12-04 21:18'
updated_date: '2026-12-05 10:00'
labels: []
dependencies: []
references:
  - openspec/specs/source-actions/spec.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/hosted-agent/spec.md
  - decision-12
  - openspec/changes/archive/2026-12-05-task-42-inspect-grouped-actions
type: feature
ordinal: 42000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A Rust function can inherit permission to set its name and visibility and gain permission to set its return type from
its own tag. Each property takes up a separate action row. The same list grows for every child type a tag permits users
to create.

The built-in `#action` extends `#root` and declares `enabled`. The property viewer shows granting tags and arguments
when an action row unfolds, but pressing `p` on that row does not open the action’s properties. The viewer should show
the root properties, the common action properties and the properties specific to the action type. Readers and agents
must keep the same choices and per-node restrictions when existing grants are grouped.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 `p` on an action opens its properties. Closing the viewer returns to the selected action.
- [x] #2 `#action` extends `#root` with `enabled` (Boolean), `granted-by` (tags) and `arguments` (ordered strings).
- [x] #3 Each tag’s `set-property` declares `allowed-properties`. Its `create-node` declares `allowed-types`.
- [x] #4 Effective lists include inherited choices once and retain the declaring tags for each choice.
- [x] #5 The picker shows one foldable row per grouped action. Unfolding lists its permitted properties or child types.
- [x] #6 Enter on a group does nothing, even with one choice. Enter on a choice starts that specific action.
- [x] #7 Each choice identifies its node path, ordered arguments and constraints. Other actions keep their behavior.
- [x] #8 Agents can read both lists as structured data and submit a permitted choice with its required arguments.
- [x] #9 Disabled choices stay inspectable. The picker, agent and direct invocation enforce each choice’s permissions.
- [x] #10 Every Rust and Markdown tag lists all properties it permits setting in `set-property.allowed-properties`.
- [x] #11 Every Rust and Markdown tag lists all child types it permits creating in `create-node.allowed-types`.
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
1. Resolve the two allowed lists from existing grants and preserve each choice’s target, declaring tags and permissions.
2. Restore action inspection and declaration navigation in the property viewer, then route selected action-list choices
   to the edit and creation flows.
3. Expose the same choices to the hosted agent and verify direct submission, saved restrictions and reviewed plans.
4. Follow the linked OpenSpec tasks for documentation, checks and finalization.

5. Fix the six review findings in discovery, picker permission checks and property viewer navigation. Add regressions
   and rerun the fast gate.

6. Bind reviewed property edits to their qualified declaration, resolve action grants against the full outline, and
   recheck property permission when the picker opens an editor. Cover each case with a regression test.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The final just check-fast passed 292 tests (90 core, 162 TUI, 40 CLI). A live terminal session followed visibility and
rust.fn to their declarations, restored the selected rows with Esc, set a function's return type to u32 and created a
named function under an impl. The packaged Rust and Markdown inventory test covered every format tag. Strict OpenSpec
validation passed all 16 items. Hosted-plan regressions and the full suite await finalization.

The delete-node inspector now explains subtree removal in its description. It takes no arguments. The action list, CLI
and hosted agent still report subtree scope. After this review fix, just check-fast passed all 293 tests and strict
OpenSpec validation passed all 16 items.

Review additions: display # on type values and individual assigned tags, prefix action labels with @, and distinguish
action and tag borders. Deletion discovery now shares the action description with the viewer and picker. No executor
consumes a scope field.

After the display and discovery updates, just check-fast passed 294 tests (90 core, 164 TUI, 40 CLI), and all 16
OpenSpec items passed strict validation.

All actions now have type #action. Its tag declaration defines both permitted list properties. Each action instance
exposes only the list for its verb. Following the type opens #action; inspecting a list opens its property declaration.

The inspector now shows parameter requirements and constraints under arguments for allowed properties and child types.
Create-node advertises its first argument as child-type in the property viewer, action list, CLI help and hosted
discovery.

Review fixes preserve disabled choices on project-added children, share one tag snapshot per discovery request and check
the selected child type again before opening a creation draft. The property viewer distinguishes actions by owner, keeps
duplicate argument names navigable and preserves the page of an unchanged type value. The fast gate passed 297 tests. A
live two-file Rust fixture showed the disabled create choice, rejected direct creation on both children and opened the
nested catalog action. Strict OpenSpec validation passed all 16 items.

Hosted plans bind each property to the qualified declaration shown for approval. The picker rechecks that declaration
before opening its editor. Grants and restrictions resolve against source nodes and tag-defined children in the same
outline. All 298 fast tests and all 16 OpenSpec checks passed. A terminal replay confirmed the Rust predicate kept its
grant and a revoked visibility choice kept the editor closed and the source unchanged. The hosted-plan unit tests run in
the full gate at finalization.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The property viewer and action list group permitted properties and child types by action. Readers can inspect each
declaration, and the picker and hosted agent recheck the selected node and grant before editing. The maintainer
delegated the final just check. It passed formatting, Clippy, all 651 Rust tests, the workspace build and all 11 recipe
tests. All 40 browser integration tests passed, including inspection, creation and changing a visibility grant. Hosted
tests confirmed create-then-edit and rejection of revoked or substituted declarations.
<!-- SECTION:FINAL_SUMMARY:END -->
