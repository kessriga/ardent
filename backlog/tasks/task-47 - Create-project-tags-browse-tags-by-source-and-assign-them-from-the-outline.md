---
id: TASK-47
title: 'Create project tags, browse tags by source, and assign them from the outline'
status: Done
assignee:
  - '@codex'
created_date: '2026-12-07 07:36'
updated_date: '2026-12-08 21:47'
labels: []
dependencies:
  - TASK-44
references:
  - openspec/specs/node-tags/spec.md
  - openspec/changes/archive/2026-12-09-task-47-project-tags
type: feature
ordinal: 47000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers and hosted agents need a shared way to define project tags. A reader tagging a node needs to see which tags
already exist and where they come from. TASK-44 lets readers declare properties on the tags they create.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Readers can create project tags in the outliner. Hosted agents can create them through the agent interface.
- [x] #2 The tag list shows all available tags, even unused ones, and distinguishes built-in tags from project tags.
- [x] #3 The list groups format and view plugin tags by supplying plugin, even when plugins share a namespace.
- [x] #4 An outline shortcut assigns a chosen tag to the selected node, preserving its type and other tags.
- [x] #5 The outline shows the tag immediately. Both the project tag and its assignment survive reopening.
- [x] #6 A property added to a new project tag through TASK-44 appears on nodes carrying that tag.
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
Follow the task-47-project-tags implementation checklist. Resolve tag identity and hierarchy first, then implement
dropdown completion, outline creation and assignment, rename and deletion, and approved hosted-agent creation.

Update tag and property pickers from terminal feedback, place new tag drafts under Project, show the insert cursor, and
route destructive confirmations through a modal. Exercise the normal editor paths and rerun the fast gate.

Test and correct tag inspector titles and deletion of copied declarations. Broaden Add Property completion to the full
catalog, open its input empty, and verify both source and tag viewers in the terminal.

Extend stored member types so builtin and provider declarations can be copied without losing their type or metadata.
Confirm the new wire types round-trip on both tag and node owners and remain usable after reopening.

Use the project tag type chain to choose property and action markers in the tag outline. Exercise rendering and
selection on direct and derived project tags.

Sort each existing source group by action, property, then ordinary tag, with full IDs in alphabetical order inside each
kind. Verify both format and view plugin groups.

List each catalog entry’s direct property declarations as foldable outline children, ending at the property row. Check
built-in, plugin, project and extension declarations, inherited exclusions, and opening a leaf’s properties.

Wire the tag definition inspector's append action to validated project configuration edits. Move the six host tags and
their declaration IDs into system.*, migrate persisted references and plugin packages, and verify that project tags can
reuse the short names.

Recover interrupted writes before tag edits, resolve generated children during deletion, preserve comments during
migration, separate rename from deletion preview, and use the outline classification in Add Property. Cover all five
review cases with regression tests.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Terminal checks covered browsing an unused tag, adding its property, assigning it to a heading, and creating #review
alongside #reviewer. Reopening kept the assignments and the heading showed the new property. Rename and counted deletion
preserved source text and repaired dependent types.

Review regressions cover property retention when an anchor moves, ambiguous moves, required lists of tags, and names
reserved by plugins. Hosted preview and review validate reference eligibility before approval, and a #property draft
reports its required fields. Terminal checks confirmed that cancellation during a project lock writes nothing, buffered
input stays with its original node, and a cross-format tag appears on the first redraw.

After review, just check-fast passed 152 core tests, 257 terminal UI tests, 18 CLI tests and 72 fast integration tests.
Strict OpenSpec validation passed all 16 items. The maintainer will run the final just check before the OpenSpec
archive.

Terminal feedback verified: Create is selected first, opening a tag draft reveals the bottom of Project in a nine-row
terminal, and Vim rename shows a steady bar at the caret. Copying a project property onto both a node and a tag retained
its integer type and settings across reopening after the original changed to String. Escape in a destructive modal
preserved the definition. The user chose independent property copies.

After the terminal feedback changes, just check-fast passed all 504 tests. Strict OpenSpec validation passed all 16
items. The final just check and archive still await finalization.

Add Property now starts empty and searches built-in, plugin, computed, project and node-local declarations. Terminal
checks on a heading and a project tag confirmed that copies of #qa-field can be deleted immediately and that Color and
List<Action> copies retain their typed values after reopening. Assigning the tag granted none of the actions stored in
its copied list. The inspector title shows one tag marker.

After the property catalog and storage fixes, just check-fast passed 511 tests and strict OpenSpec validation passed all
16 items. The maintainer will run the final just check.

The tag outline sorts each source group by kind and full ID, using @ for actions and ⁘ for properties. Each entry
unfolds to its direct property declarations, including local extensions. In a real terminal, a derived action showed
only its own property, renaming kept its inspector open, and deletion returned selection to the owner. A Markdown
heading showed its own level declaration.

After the outline changes, just check-fast passed 514 tests. Strict OpenSpec validation passed all 16 items. The final
just check remains with the maintainer.

The definition inspector now appends a prototype from its tags row. A terminal check assigned reviewer to issue,
reopened it, then assigned a project tag named node to a heading and verified its stored ID and unchanged source.
Built-in IDs and their properties now use the reserved system namespace. The project migration rewrites typed config and
@tags values; its second run on a migrated project made zero writes.

Group labels use capitalized package names, including Markdown Task. The shared dropdown uses nucleo-matcher to find
qualified IDs from partial words such as sys ro while keeping selections bound to their original values.

Review regressions cover interrupted creation, tag deletion on generated children, renaming with ambiguous anchors, YAML
comments during migration, and inherited project properties in Add Property. In the terminal, deleting a tag after
interrupted creation allowed the next sync to finish. Deleting it from a generated child cleared its inherited value,
and selecting a project property inherited through tags copied its Integer declaration.

After all five fixes, just check-fast passed 522 tests and strict OpenSpec validation passed all 16 items. The
maintainer will run the final just check.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Project tags can be created, assigned, renamed and deleted in the outline. The tag browser groups definitions by source
and shows their direct properties. Searchable pickers support qualified names and independent property copies. The
migration moves host tags into the system namespace and frees their former names for projects.

The maintainer delegated the final just check. It passed after the last fix, including Rust formatting, Clippy, all
1,019 workspace tests, the workspace build and all 11 recipe tests. The full suite caught a regression when ardent init
changed the enabled plugins. The fix preserves authored configuration while validating the namespaces derived from the
new selection.

Archived the completed OpenSpec change and verified that all 16 requirements from its four capability deltas match the
main specs. Strict validation passed all 15 remaining OpenSpec items.
<!-- SECTION:FINAL_SUMMARY:END -->
