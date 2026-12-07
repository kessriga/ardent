---
id: TASK-44
title: >-
  Add property declarations to tags and outline nodes through the property
  viewer
status: Done
assignee:
  - '@codex'
created_date: '2026-12-05 11:14'
updated_date: '2026-12-07 15:36'
labels: []
dependencies:
  - TASK-43
references:
  - TASK-43
  - openspec/changes/archive/2026-12-07-task-44-add-property
type: feature
ordinal: 44000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers can already declare properties in project configuration. In the outliner, readers add a named, typed property
through the property viewer for a tag or for one concrete node. A tag declaration applies to nodes carrying the tag. A
declaration on a concrete node belongs to that node alone. An entity with `final: true` rejects new declarations.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Readers add declarations only through the property viewer for an eligible tag or node.
- [x] #2 A typed tag property and its allowed values survive reopening and apply to nodes carrying the tag.
- [x] #3 Support fixed options and references restricted by tag, including inherited tags.
- [x] #4 Duplicate names on one owner and additions to final entities report an error and preserve project data.
- [x] #5 After reopening, a node keeps its own declaration. A sibling with the same type and tags does not acquire it.
- [x] #6 Property declarations remain available through type and tags for either setting of `inherit-value`.
- [x] #7 A fresh node shows `final: false` and accepts its own property even when its type is final.
- [x] #8 A final entity still permits edits to existing writable properties, including appending to a list.
- [x] #9 In the property viewer, pressing `o` starts adding a property to an eligible entity.
- [x] #10 The draft and the saved property appear at the bottom of the group for the entity receiving the declaration.
- [x] #11 `@add-property` takes no arguments. Its draft requires `root.name` and `property.value-type`.
- [x] #12 A node’s anchored `@tags.yaml` entry preserves its declaration across reopening, even with no value.
- [x] #13 The declaration and value follow a reattached anchor and stay together in an orphaned entry.
- [x] #14 A node and a tag can each declare the same name. Each appears in its owner’s group with its own value.
- [x] #15 A project tag can supply and edit typed values in fields. Descendants inherit each value according to its
      declaration and can override it locally.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Changed Markdown is formatted with rumdl
- [x] #2 README and specs match the new behavior
- [x] #3 OpenSpec change archived in the same PR when the task has one
- [x] #4 Record the maintainer’s passing just check after the last code fix.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Implement the approved OpenSpec change in three steps. Resolve value inheritance independently of declarations. Save tag
and node declarations through their existing project storage. Connect the property viewer and verify creation,
reopening, recovery and restricted edits.

Address the four review findings. Reconcile fixed Reference choices with their targets, diagnose ineligible project tag
fields, append declarations after existing extension members, and defer source scans until creation needs Reference
choices. Add regression tests and rerun just check-fast.

Track every project Reference in fields, named child defaults and fixed choices, even before selection. Store the target
fingerprints with the project config and use the same path resolution and verified moves as view references.

Keep references on surviving siblings when a verified deletion changes their node paths. Exercise configured and stored
references, source actions, repeat sync and the collision where a survivor occupies a deleted path.

Verify compact reference labels on focus changes. Exercise declaration setting edits on project and node owners,
including inheritance, fixed choices and target tags, with rejection of conflicting saved values.

Keep allowed-values visible and read-only after declaration. Check both ownership paths and preserve scalar value
pickers. Track list editing in TASK-48.

Keep fixed String choices literal during sync and deletion, accept recorded config orphans, defer reference choices
until needed, and reject restriction edits when the target scan is unavailable. Cover all four regressions and run just
check-fast.

Capture fixed String field names when staging a journaled tag view. Verify replay after a declaration edit and recovery
from existing journals.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The Boolean `property.inherit-value` on `#property` defaults to true. Each property declaration controls whether
prototype values reach an entity through its type and tags. With either setting, the entity inherits the declaration and
can supply its own value. Explicit defaults for named children still apply.

Set `inherit-value` to false on `tag.final` and `root.description`. Every fresh concrete node starts open and has its
own description. For example, a reader can add `review-note` to the function node `parse` even though its type,
`rust.fn`, is final. Adding the property directly to `rust.fn` fails. The viewer and the permission check must use the
same value of `final` for the selected entity. Keep `inherit-value` true on `tag.actions` and preserve the existing
rules for combining grants.

In the property viewer, press `o` to invoke the add-property action. Show the draft at the bottom of the group for the
entity receiving the declaration. Keep the saved property in that group. In the outline, `o` still creates a child.

The `@add-property` action takes no arguments. It creates a `#property` declaration. The draft asks for `root.name` and
`property.value-type` and can include allowed values.

Store a node’s own property declarations and values together in its anchored `@tags.yaml` view entry. Saving a
declaration persists it even before the reader supplies a value. If sync reattaches the entry after a rename or move,
the declaration and its value follow the anchor. An orphaned entry retains both for recovery.

A node and a tag can each declare `priority`. The viewer shows each declaration in its owner’s group and keeps their
values independent. A second declaration with the same name on the same owner fails.

Project tag definitions accept fields keyed by qualified project property names. A tag keeps its own values for either
inherit-value setting. A concrete node can override an inherited value, and clearing a tag override restores the next
eligible prototype value.

Review verification passed with just check-fast (115 core tests, 214 TUI tests and 59 CLI integration tests). In the
packaged Rust terminal, review-note survived reopening on parse alone. A final project tag accepted a priority edit and
clearing restored the inherited value. Adding a fixed-choice property to review succeeded, and a duplicate preserved
configuration bytes. The maintainer will run just check on the review branch before archiving and closing the task.

The review fixes passed just check-fast (116 core, 214 TUI and 60 CLI integration tests). After a file rename, sync
moved a node-local fixed Reference choice and its selected value together. Sync diagnosed an ineligible project tag
field and accepted its correction. The property viewer saved a new declaration after existing extension properties. A
source rename preview left an unrelated file unread, and creating a child with a required Reference read that file and
offered its target. The maintainer owns the full gate.

Project config now stores target fingerprints under refs. A packaged terminal run captured the fingerprint of an
unselected Reference on its first save. Integration tests moved both choices after a cache rebuild, recovered renamed
tag fields and named child defaults, and kept references attached through a verified sibling swap. An interrupted swap
replayed once and preserved a competing config edit.

Verified deletions preserve references to renumbered survivors and give each deletion a 128-bit ID from the operating
system. Deleted targets retain their former node paths and fingerprints across project configuration and view entries.
In an interruption test, the process stopped after publishing the source and one of 120 views. With the cache cleared,
sync recovered all 120 views with the same deletion ID. The previous binary rejected the new status and preserved
affected files.

The property viewer edits inheritance, required, inline and empty visibility, descriptions, fixed choices and reference
target tags on project and node-local declarations. A terminal run changed inheritance on review.priority, saved and
cleared fixed choices, and rejected a list excluding a prototype value without changing the config. On fn emit the
viewer saved a local description and markdown.item as a reference target tag, rejected an incompatible tag, and showed
the full address only on the focused row.

Allowed-values on a saved declaration is read-only in the property viewer. Readers can still supply fixed choices when
declaring a property and use its picker to select a value. TASK-48 tracks adding, changing and removing list items.

Unfocused orphaned references carry a multiplication sign before the target name. Sync supplies orphan status for saved
references in project configuration and view entries.

Fixed all four findings from the PR 62 review. Fixed String choices retain marker-shaped text, and recorded project tag
orphans permit later syncs and actions. Reference pickers load the target catalog on first edit. Changing target-tag now
fails when a selected target file cannot be scanned. The final just check-fast passed 408 tests and strict OpenSpec
validation passed 16 items. Terminal checks covered picker ordering and rejecting and retrying target-tag edits on
project and node-local declarations. The maintainer will run just check.

Schema-5 move and deletion journals record the fixed String fields used by affected tag views. Recovery uses the
recorded names, including an empty set. Journals from schemas 1 through 4 retain their previous replay behavior. In CLI
checks, both an interrupted move and an interrupted deletion recovered after a declaration edit and cache removal.
Schema-2 and schema-4 replay also succeeded. The final just check-fast passed 408 tests and strict OpenSpec validation
passed all 16 items.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Readers can declare properties on a project tag or an individual outline node through the property viewer. Final
entities reject new declarations and allow edits to existing values. A property declaration controls whether its value
is inherited. References follow verified moves and retain a distinct orphan when a deleted path is reused.

Schema-5 move and deletion journals preserve fixed String choices during recovery. Existing journals from schemas 1
through 4 remain readable. Editing a saved list is tracked in TASK-48.

The delegated final just check passed on December 7, 2026. Formatting, Clippy, the workspace build, all 859 Rust tests
and all 11 recipe tests passed. The OpenSpec change was archived and its 15 requirements were synchronized across four
specifications.
<!-- SECTION:FINAL_SUMMARY:END -->
