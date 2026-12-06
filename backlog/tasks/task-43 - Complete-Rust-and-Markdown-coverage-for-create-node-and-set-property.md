---
id: TASK-43
title: Complete Rust and Markdown coverage for create-node and set-property
status: Done
assignee:
  - '@codex'
created_date: '2026-12-05 01:02'
updated_date: '2026-12-06 08:03'
labels: []
dependencies:
  - TASK-42
references:
  - openspec/specs/source-actions/spec.md
  - openspec/specs/node-tags/spec.md
  - openspec/changes/archive/2026-12-06-task-43-source-action-coverage
type: feature
ordinal: 43000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers and hosted agents need to build and edit a Rust or Markdown outline through its format plugin. TASK-42 groups
the choices that plugins already offer. This task fills the gaps in those choices, including setting the declared type
of a Rust field.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Each Rust and Markdown parent offers every valid child type permitted by its tags through @create-node.
- [x] #2 Each Rust and Markdown node offers every editable source property through @set-property.
- [x] #3 Both callers’ field type and checkbox edits survive sync, preserving other bytes. Heading levels are read-only.
- [x] #4 The action picker and hosted agent expose the same choices, ordered arguments and constraints.

- [x] #5 Both entry points can create a child under its parent and then set a property on the new node.
- [x] #6 Tests cover every valid parent-child pair and editable property. Invalid or disabled edits write nothing.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 README and specs match the new behavior
- [x] #2 OpenSpec change archived in the same PR when the task has one
- [x] #3 Record the maintainer’s passing just check after the last code fix. For planning alone, run the docs checks.
- [x] #4 Format changed Markdown with rumdl.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Implement the approved creation preview in the shared action model, resolve required declarations against
format-provided prospective nodes, and connect the picker, CLI and hosted agent. Verify bundled Rust and Markdown
components, then run the implementation gate before maintainer finalization.

Save required authored properties with the verified new node in its per-source tag view. Include both results in
approval and recover interrupted publication on sync, preserving competing edits.

Address all nine review findings. Verify stored property edits, source and tag-view approval, anchor conflicts and
permissions. Exercise generated descendants, parent defaults and dependent hosted steps. Cover buffered picker input and
multiline values in the terminal. Run the fast gate and targeted regressions before returning the final gate to the
maintainer.

Update action declarations and group the inspector by owner. Replace the inline type list with a keyboard-operated
dropdown and use property glyphs in the draft. Model extension permissions as final and collect applied tag references
under tags. Verify existing config compatibility, rejection of structural extensions, and the complete keyboard
workflow.

Keep inline description previews to one line in the inspector and action menu. Unfold to read the full description with
word wrapping, verify narrow panes and navigation, then review the task branch.

Resolve the set-property value description from the chosen property. Use a keyboard dropdown for Boolean values, tag
references and explicit allowed values in property edits and creation fields. Verify both inspector and action entry
points.

Address the review regressions in required values, named children and Rust declarations. Render a borderless completion
menu at the active property value, cover each regression and run the fast gate.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Implemented typed selectors and parent-specific inputs. Native guest tests cover the grant tables. The packaged terminal
and hosted-plan tests create and edit both a named Rust field and a Markdown checkbox. TASK-44 and TASK-45 cover
declaration authoring and the general value picker.

All 20 hosted-plan tests passed. The packaged Rust plugin accepted 104 advertised creates across 27 contexts. The old
Rust component also created a function with the updated host. The maintainer will run just check before the change is
archived.

The final just check-fast passed (91 core, 167 TUI, 42 CLI). Native guest tests, both packaging tests, the packaged
plugin and picker checks, and strict OpenSpec validation passed.

Creation now declares only child-type. Shared preview collects required properties by owner, including typed values for
a project's tag view. Approval publishes the verified source and tag entry. Sync recovers interrupted publication and
preserves conflicting edits. Four recovery tests and a public CLI regression cover both publication phases, stale
approvals, file modes, read-only destinations and entry identity. The final implementation gate passed 100 core, 170 TUI
and 43 CLI tests. All 30 hosted tests, both packaged terminal workflows, guest and format host tests, packaging tests
and strict OpenSpec validation passed. The maintainer owns the final just check before archive.

Review fixes cover required properties on generated descendants, named-child defaults, allowed values on existing
entries, and conflicts with orphaned tag assignments. Approval detects comment-only edits and protected tag files.
Hosted plans follow anchors moved by earlier steps. The picker retains buffered input, accepts multiline text with
Alt+Enter, and requires fresh confirmation. After the last code change, just check-fast passed 315 tests. Separately, 33
hosted tests, four recovery tests and three packaged terminal tests passed on macOS. Strict OpenSpec validation passed
all 16 items. The maintainer owns the final just check before archive.

Manual testing changes landed in the action and tag inspectors and the child creation form. The action declaration owns
the existing offered list and enabled flag. Dividers identify property owners. The child-type dropdown supports j/k and
arrow keys, and confirmation uses the outline property marker. Final tags reject added children and properties while
accepting tags on the definition. The packaged CLI accepted both old and current configurations and rejected direct
extensions to rust.field. After the last code change, just check-fast passed 322 tests and all 42 packaged browser
terminal tests passed. Strict OpenSpec validation passed all 16 items. The maintainer owns the final just check.

Unfolded property values display without dividers. The focused inspector groups top-level properties by contributor. The
child-type dropdown uses the standard title inset and leaves one cell of right padding. The actions list and the action
picker both show each action’s declared description. After these changes, just check-fast passed 323 tests, all 42
packaged browser tests passed, and strict OpenSpec validation passed all 16 items. The maintainer owns the final just
check.

The review reproduced a Rust parameter creation bug in the bundled plugin. For fn f((x, y): (u8, u8)), preview accepts
another parameter named x and execution writes the duplicate binding. rustc rejects the result with E0415. A plain
parameter named x is handled correctly. This finding remains open for task finalization.

Action, argument and property declaration descriptions now have one-line previews. Unfolding reveals the full text.
Review fixes cover reading after a resize, paging field help while typing, and inspecting the metadata of an action
argument. The fast gate passed all 326 tests, all 42 packaged browser tests passed, and strict OpenSpec validation
passed all 16 items. The maintainer owns the final just check.

The set-property value argument now uses the selected declaration’s description. Boolean, Tag and explicitly restricted
properties offer a dropdown in edits and creation. Project properties accept value-type: tag. The fast gate passed all
334 tests, the packaged terminal suite passed all 43 tests, the hosted action-description regression passed, and strict
OpenSpec validation passed all 16 items.

Fixed the previously reported destructured parameter collision, import conflicts and function generic defaults. Named
child requirements now accept a matching written field and retain its stored properties. Required strings reject empty
edits and sync revalidates older tag views. The borderless dropdown opens at the edited value. Verified the child-type
menu in a terminal, all 335 fast-gate tests, 61 Rust guest tests and 16 strict OpenSpec checks. The maintainer owns the
final just check.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The picker, CLI and hosted agent use the same Rust and Markdown source actions. Creation previews the chosen child type,
requests missing required properties, and saves source and authored values together. The outliner uses a borderless
dropdown for constrained fields. Heading levels remain read-only.

The delegated just check passed on the PR sources with the final lint and tag-reference test fixes: formatting, Clippy,
721 workspace tests, build and 11 recipe tests. All 139 guest tests and both packaging tests passed. The archive
incorporates 32 requirements into eight canonical specs and preserves overlapping TASK-36 behavior. Strict OpenSpec
validation passed all 15 remaining items.
<!-- SECTION:FINAL_SUMMARY:END -->
