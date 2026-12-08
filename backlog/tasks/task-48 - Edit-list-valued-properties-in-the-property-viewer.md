---
id: TASK-48
title: Edit list-valued properties in the property viewer
status: Done
assignee:
  - '@codex'
created_date: '2026-12-07 12:39'
updated_date: '2026-12-08 08:48'
labels: []
dependencies: []
references:
  - TASK-44
  - openspec/changes/archive/2026-12-08-task-48-edit-list-properties
type: feature
ordinal: 48000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers can inspect list-valued properties, but they need a way to work with individual items in the TUI. A property
declaration’s allowed-values list is one such list on both project tags and outline nodes.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Readers can add, edit and remove list items. Other items keep their values and order.
- [x] #2 Readers can add the first item to an empty list and remove the last item from a writable list.
- [x] #3 Editing allowed-values on a tag or node updates its picker and persists after reopening.
- [x] #4 A final owner permits edits to an existing writable list.
- [x] #5 Renaming a choice updates every saved use of that declaration, including hidden uses.
- [x] #6 Removal that excludes saved uses offers replacement or cancellation. Invalid or cancelled edits preserve data.
- [x] #7 Empty fixed choices allow any otherwise valid value.
- [x] #8 Unset works on writable optional properties inline and in the viewer.
- [x] #9 Editing assigned tags preserves qualified values through removal and reapplication.
- [x] #10 Inherited values follow their provider until edited. Owned empty values survive reopening.
- [x] #11 Disabling inheritance confirms the affected count. Enabling it again preserves existing owned values.
- [x] #12 Lists preserve typed values, duplicates and item restrictions after reopening.
- [x] #13 A cleared tag color uses default styling. Each required flag keeps a concrete Boolean.
- [x] #14 Integer and List<Integer> expose inclusive min and max through the composite type settings API.
- [x] #15 Bounds apply alongside fixed choices. A conflicting bound edit preserves the declaration and its saved values.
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
Follow the linked OpenSpec change. Establish value ownership and membership, implement recoverable declaration edits,
then connect list editing, unset and effect previews in the property controls.

Recheck property dependencies at journal publication, preserve reference identities during creation, validate final
reference choices, and repair optional unset, Vim Escape and explicit empty String display. Exercise the reported
examples and run the fast gate on the clean example fixture.

Apply the maintainer’s pre-release format decision: write schema 1 for authored records, caches, and all recovery
operations. Keep move, delete, and property recovery identifiable from their contents. Route x through the selected
property’s writer with a locally owned, validated default and preserve the required guard.

Inspect the saved item.2 declaration, distinguish allowed choices from its current list, and split List creation into
container and scalar element selection. Verify the saved example and the creation flow in the browser.

Extend delete-property to owned declarations and retain per-item deletion; render only actual list items; initialize a
newly created restricted list from its typed choices. Exercise the node and tag writers, reopening, confirmation, and
inheritance.

Use bracketed summaries for list properties inline and in the viewer, including empty and derived lists. Center
declaration deletion confirmation above the current view. Verify tag colors, list folding, cancellation and confirmed
deletion in terminal and run the fast gate.

Separate property creation (o) and list append (a) in the inspector and inline. Render restricted values like other
values until the picker opens. Verify the key routing, hints and display.

Start empty Vim text fields in Insert, including appended list items, and verify direct numeric entry, existing values
and keyboard pickers.

Repair ineligible reference lists and equivalent numeric choices, preserve Vim declaration drafts on Escape and show
literal strings verbatim. Recheck choice-edit source ownership and preserve YAML property order, verify the inheritance
catalog and correct the append shortcut in the spec. Cover the review reproductions with regression tests and terminal
checks.

Extend TASK-48 with a type-owned settings API. Implement inclusive optional integer bounds for scalar and list items,
expose them under value-type, and check existing choices and saved uses before accepting a tighter bound. Exercise
editing, unset, creation, and reopening through the browser.

Reproduce setting min on the node-local count property, correct the viewer error, and verify saving and reopening
through the terminal.

Route browser errors to the bottom message bar and preserve action rows while a property save refreshes their
availability. Check correction, paging and action changes.

Repair action refresh and diagnostic selection, failed-dialog paging, typed Number defaults, plugin unset ranges and
YAML sequence edits. Add regression tests and run the fast gate with the committed example fixture.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Implemented property lists and per-item restrictions for all six project scalar types. Browser checks covered
project-wide rename, counted replacement and cancellation, two tag detach/reapply cycles, stored and Rust source unset,
and required-value copies. Reopened sibling nodes verified copy-on-write lists, duplicate strings with commas, integer
storage and owned empty lists. The maintainer will run the final just check.

Verified required integer-list input during Rust node creation, edits on final owners, Reference-list duplicates and
literal String lists after a rename, and multi-file recovery after cache loss. Conflicting writes preserve the recovery
receipt and external edits. Custom tags can clear and restore their color. The Boolean declaration settings required,
inline, inherit-value and enabled retain concrete values.

Property rows now occupy one line in the viewer and inline. A terminal check on root.tags showed its description ending
in three dots, allowed-values: [], and a project tag in the assignment picker.

The property viewer now supports renaming project and node-local declarations. Terminal checks covered renaming a
property with a saved value, selecting a constrained String, editing its choices, and appending and deleting individual
tags and typed list items. An unset constrained scalar shows the available choices until the reader selects a value.

Resolved the seven review findings. The browser preserves Vim list drafts and distinguishes a saved empty String from an
unfilled property. Reference declarations validate every fixed target on creation and edit. A timed external edit
introduced another use during rename staging and was preserved. Interrupted creation and deletion both recovered the
same reference identities after cache loss.

Ardent 0.0.0 writes schema 1 throughout. Browser and CLI checks confirmed typed default resets, rejection of excluded
defaults, local visibility set to true, a source-backed Rust reset, and writeback from an editable schema 2 file with
YAML aliases.

Final review verification passed 443 tests with just check-fast using the committed example data. Strict OpenSpec
validation passed all 16 items. The maintainer’s full just check and the OpenSpec archive remain outstanding.

The property creation picker now asks for List and then one scalar item type. Replayed item.2 on a copy of the saved
notes.md example: unfolding its empty haha list showed both allowed choices, appending zcxv saved one item, reopening
preserved it, and deleting it revealed the choices again.

After the picker and unfolding changes, just check-fast passed 445 tests with the committed examples. All 16 strict
OpenSpec checks passed.

The property viewer shows only saved list items. Creating a restricted list initializes its choices and its value
together, including on format tag extensions in schema 1. Browser checks on a copy of notes.md showed only asdf on
item.2’s existing haha, while the picker retained asdf and zcxv. The d action removes a selected list occurrence or,
after confirmation, deletes a declaration from its owner. Inherited declarations remained protected even with a local
copy. Cancelling preserved the data. Deleting a shared declaration removed detached uses and preserved an unrelated
same-named property.

After the declaration deletion and list creation changes, just check-fast passed 448 tests in a clean checkout with the
committed example fixture. All 16 strict OpenSpec checks passed. The maintainer will run the final just check.

List summaries now use square brackets inline and in the viewer, including tags, fixed choices, children, actions and
arguments. Confirmed on a copy of item.2 that haha displayed its one saved String and both tags appeared in order.
Declaration deletion opens a centered dialog. Terminal checks covered confirmation, cancellation without writes,
resizing and paging a long name. The final just check-fast passed 449 tests with the committed example fixture. All 16
strict OpenSpec checks passed. The maintainer’s full just check remains pending.

Property navigation now binds o to declare and a to append. A restricted scalar shows its current value and opens its
choices on edit. Browser checks on a copy of item.2 verified both shortcuts from #review, creation from an inline
property, and the saved value after reopening. The fast gate passed all 450 tests with the committed example fixture.
All 16 strict OpenSpec validations passed. The maintainer owns the final full gate.

Blank text fields now start in Vim Insert mode. A terminal check on a copy of the example appended 42 and -7 to the
integer list, reopened a saved item in Normal, typed a new property name and a blank String directly, and reopened the
saved list. Tag items still opened their choice picker. All 450 fast tests and 16 strict OpenSpec validations passed.
The full gate remains with the maintainer.

The browser can repair several unavailable Reference list items in one draft. Cancelling leaves the saved list intact.
Equivalent Number choices share one identity, and older duplicates can be repaired while retaining saved values. In Vim,
Esc keeps declaration text in Normal mode and each new blank choice starts in Insert. Literal String list items keep
their full text in the viewer, inline and in pickers. A node-local choice edit rechecks its source through publication.
Editing a shared YAML mapping preserves declaration order for every reader. The inheritance preview includes enabled
format types and nodes reached through #node. Terminal checks exercised each case, including a source replacement during
staging, cancellation and reopening.

After these repairs, just check-fast passed all 457 tests with the committed example fixture. All 16 strict OpenSpec
validations passed. The maintainer will run the final just check.

Integer and List<Integer> expose optional inclusive bounds through CompositeTypeSettings. Terminal checks covered
saving, clearing, reopening, rejecting out-of-range values and preserving concurrent edits and unrelated YAML alias
readers. The approved forms use schema 1. All 467 fast tests and 16 strict OpenSpec checks passed with the committed
example fixture. The maintainer will run the final just check.

The property viewer now keeps the selected bound after setting or clearing it on an empty Integer or List<Integer>
property. Cursor restoration matches the field and the underlying type. Open value drafts still check the full type,
including its bounds.

Browser errors now appear in the bottom message bar, including errors from the property viewer, formulas, deletion
confirmations and agent dialogs. The viewer keeps the last action list visible during rediscovery and checks current
availability before an action edit. A terminal check on item.2 rejected an invalid Integer minimum, accepted a
correction and kept action rows populated throughout a count edit.

All six review findings are fixed. Property renames and deletions preserve sibling YAML comments, and named child
defaults save the permitted numeric representation. Unset waits for current action availability. Action errors follow
the inspected node, and failed dialogs page through both errors and completed steps. Source plugins declare their
delimiters and the host checks the editable value range. The TUI removed a Rust return type and visibility while
preserving async and the function body. All 471 fast tests, the native guest and packaging tests, and all 16 strict
OpenSpec checks passed. The maintainer owns the final just check.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Readers can edit typed lists from the property viewer, replace saved uses of a choice, and reset optional properties
inline or in the viewer. An unchanged edit keeps an inherited value linked to its provider. Integer and List<Integer>
declarations support inclusive minimum and maximum bounds through the composite type settings API.

The maintainer delegated the final `just check`. Formatting, Clippy, all 971 workspace tests, the workspace build, and
all 11 recipe tests passed with the committed example fixture. The separate guest workspace passed 159 tests, and both
packaging tests passed. Strict OpenSpec validation passed after syncing 25 requirements into three specs and archiving
the change in PR #63.
<!-- SECTION:FINAL_SUMMARY:END -->
