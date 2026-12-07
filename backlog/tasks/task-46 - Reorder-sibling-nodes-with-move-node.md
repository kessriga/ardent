---
id: TASK-46
title: Reorder sibling nodes with move-node
status: Done
assignee:
  - '@codex'
created_date: '2026-12-06 08:14'
updated_date: '2026-12-07 02:06'
labels: []
milestone: m-4
dependencies: []
references:
  - TASK-38
  - openspec/specs/source-actions/spec.md
  - decision-12
  - openspec/changes/archive/2026-12-07-task-46-reorder-siblings
type: feature
ordinal: 46000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers and hosted agents can reorder nodes that share a parent. TASK-38 covers moving a node to another parent or
tracked file.

Markdown support covers every source-backed sibling sequence whose new order preserves each node's kind, parent and
contents. This includes mixed blocks at the file root, under headings, and inside quotes and list items: heading
sections, paragraphs where outlined, lists, fenced and indented code blocks, block quotes and pipe tables. Items in
ordered and unordered lists move with their checkbox markers and nested blocks. YAML and TOML front matter must stay at
the start of the file.

Rust support covers every source-backed sibling sequence in the Rust outline for which the requested order is valid.
This includes items of different kinds at the file root, in inline modules and in function bodies, and members of
traits, inherent impls, trait impls and extern blocks. It also includes named and tuple fields of structs and enum
variants, union fields, enum variants, function parameters, generic parameters, where predicates and attached
annotations. Each move preserves the selected subtree and the syntax required at both boundaries.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Compare destination arguments for `move-node` and document the chosen form with an example.
- [x] #2 The outline and hosted agent can move a permitted node earlier or later among its siblings.
- [x] #3 After sync, the node keeps its parent, content and descendants. Other siblings keep their relative order.
- [x] #4 Tests cover first and last positions. Invalid or out-of-parent moves leave the source intact.
- [x] #5 In the outline, configurable Alt+j and Alt+k move the selected subtree down or up by one sibling.
- [x] #6 Both shortcuts move immediately, without an action window or approval. Sync keeps the moved node selected.
- [x] #7 Moving past the first or last sibling leaves the source and selection unchanged.
- [x] #8 Only the source needs a move grant for a reorder. Changing parents requires a receipt grant.
- [x] #9 Both callers accept move-node before or after a sibling node path. Hosted-agent moves require plan approval.
- [x] #10 Markdown sections move with their content. A move that would change heading parentage leaves the file intact.
- [x] #11 Both callers can reorder every Rust sibling sequence listed above in any order Rust syntax permits.
- [x] #12 Tests cover each Rust sequence, including mixed module items, named and tuple fields, and enum variants.
- [x] #13 Rust moves preserve attached docs and attributes, descendants, and unrelated bytes, with valid separators.
- [x] #14 Moving a receiver away from first position is rejected and leaves the source intact.
- [x] #15 Both callers can reorder all Markdown sibling sequences that preserve node kinds, contents and parentage.
- [x] #16 Tests cover mixed Markdown blocks and nested lists, including ordered, unordered and checkbox items.
- [x] #17 Markdown moves preserve container markers, indentation, line endings and unrelated source bytes.
- [x] #18 Moving front matter from the file start or merging distinct sibling blocks leaves the file intact.
- [x] #19 After a reorder, view entries, tags, action restrictions and references stay attached to their original nodes.
- [x] #20 This covers moved and displaced siblings and their descendants, even when another node takes an old path.
- [x] #21 Swap checkboxes with distinct deadlines. After sync each keeps its deadline and the moved one stays selected.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 README and specs match the new behavior
- [x] #2 OpenSpec change archived in the same PR when the task has one
- [x] #3 Record the maintainer’s passing final just check for code changes or the docs checks for planning alone.
- [x] #4 Format changed Markdown with rumdl.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Follow openspec/changes/archive/2026-12-07-task-46-reorder-siblings/tasks.md. Verify the sibling permutation and format
boundaries, preserve saved data through publication, then connect the outline and hosted agent to the shared action.

Address PR review: preserve view file metadata and bind receipt recovery to the published source file; move separator
ownership into format plugins; verify differently indented Markdown siblings; avoid unrelated placement discovery during
agent review and batch public discovery; validate the active picker target and display all error messages outside the
Explorer. Add regressions and run the fast gate.

Second review: enforce Rust lexical owners, accept Markdown scanner indentation outside the moved interval, preflight
stored creation with the same metadata rules used to publish, and identify missing reorder sources. Preserve queued
shortcuts and pageable diagnostics, fix unbound retry hints, and avoid reparsing unrelated views when binding action
revisions. Verify all reported cases and rerun the fast gate.

Keep move argument metadata independent of the current outline. Describe direction and the required sibling node path
once, offer legal pairs to the picker and agent, and verify asymmetric placements and rejection of an unoffered move.

Remove the offered property from all action declarations and inspector projections. Display long node paths with the
same one-line ellipsis and full-text access as descriptions. Verify both interfaces and update the specs.

Use the displayed type and every tags reference for transitive property lookup. Drive inspector rows from qualified
declarations, retain concrete values and edit targets, and verify tag.final, optional references, diamonds and cycle
checks.

Use the same tag definition for inline unfolding and t. Group inherited declarations under the direct type and listed
tags. Skip headings during navigation. Tab folds the current property’s group and Shift+Tab toggles all headed groups.
Move selection to the next visible property or the previous one when needed. Restrict children to fixed tag-provided
children. Verify group navigation, edits and refresh.

Make top-level group separators selectable and return focus there on collapse. Keep inline property expansions free of
separators. Verify keyboard navigation, rendering and selection across refresh.

Introduce the node prototype and distinguish structural format types from mixins. Move node edit and structural grants
to their prototype, bind existing source text values to node.content, and verify inspection, plugin discovery and
creation with the bundled packages.

Declare action membership on the tag and node prototypes. Keep permitted child types supplied by format and project
grants. Make the fixed-children declaration inspectable and document prototype ownership in the project guide.

Resolve plugin tag IDs from a declared namespace while preserving package identity for loading and stored entries.
Declare markdown.task.deadline in markdown-task, attach the mixin to eligible checkboxes, and verify inspection,
editing, namespace sharing, collision handling and existing deadline files.

Compose view mixins as prototypes of the target type. Verify the checkbox type, the tags on each instance, and editing
an inherited deadline.

Update the type of project-supplied fixed children to node, preserve format-specific types and source boundaries, and
let p inspect concrete child rows using their own properties.

Resolve t from the selected inspector row, following displayed tag references first and otherwise opening the property,
action, argument or child type.

Validate edits in fixed-child inspectors after refresh, use each child’s display label in its title, and keep tag
reference inspection separate from tag definition navigation. Cover all three with keyboard tests.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Implemented same-parent move-node for the outline, CLI and approved agent plans. Verified 17 additional Rust and
Markdown source permutations through the packaged CLI. A terminal session moved a checkbox with Alt+j and Alt+k,
including rapid presses and the last-sibling boundary, and checked its saved deadline after reopening. The fast gate
passed all 348 tests. The hosted-plan unit tests and final just check remain for maintainer verification before archive.

Review fixes passed all 352 tests in just check-fast. In a terminal, Alt+j on a Rust doc comment above a function kept
selection and source unchanged and showed the error only in the message bar. Removing a file while its move picker was
open blocked submission. Replayed 17 Rust and Markdown source permutations through the packaged CLI and checked the
reported punctuation, indentation and line-ending cases. The sidecar test preserved extended attributes through ordinary
sync and reorder and rejected a different source file with identical bytes during recovery. With compiled plugins
cached, listing 498 placements on a 250-item Markdown checklist took 0.29 seconds, including when a heading followed the
list. Strict OpenSpec validation passed all 16 items. The maintainer's full gate and archive remain pending.

Second review fixes passed all 355 tests in just check-fast. The bundled Rust plugin preserves lexical blocks, and
Markdown can move the last of three list items to the first position, including inside a quote. Stored creation rejects
an unsupported macOS sidecar flag before changing source. The terminal retained queued movement after a rejection, paged
project warnings alongside a refresh error, and showed the configured retry key. With 15,000 unrelated saved entries,
listing actions took a median of 0.54 seconds over five runs (0.33 seconds with those entries removed, 2.7 seconds
before the fix). Changing an incoming reference in a different view still changes the action revision.

The move signature now declares before and after plus a required NodePath. The inspector, action picker and hosted agent
use the computed direction-and-sibling pairs. With Markdown headings at different levels, the packaged CLI offered and
accepted before Install, rejected after Install at the same revision, and preserved the file on rejection. All 356 tests
in just check-fast and all 16 items in strict OpenSpec validation passed.

Removed the offered property from the action declaration and all action inspectors. The picker and hosted agent still
list executable choices. Long node paths now fit on one row with an ellipsis. Terminal regression tests cover the
screenshot path, folding and unfolding it, and choosing a move by its full path. The fast gate passed 357 tests, and all
16 items passed strict OpenSpec validation.

Property inspection now follows type and every listed tag at each level, including optional references. Actions,
arguments, property declarations and source nodes share the same declaration lookup. Qualified identities keep rows
distinct and preserve selection when labels collide. Required tag application and write permissions keep their existing
rules.

The property lookup regressions and surrounding fast gate passed (105 core, 198 terminal and 56 CLI tests). Strict
OpenSpec validation passed all 16 items.

Unfolding a tag now shows the same definition as t. Inherited properties appear once under a direct type or tag;
children lists contain only fixed children. Tab folds the selected property’s group. Shift+Tab toggles all headed
groups. Keyboard regression tests cover mixed fold states, both cursor fallbacks, and nested inspectors. An individual
tag reference’s p view retains the incoming reference settings.

Top-level group separators now accept the cursor. Tab folds the containing group and selects its separator. Tab reopens
the group in place. Inline expansions retain the standalone property order and omit separators at every depth.
Regression tests cover the expanded Rust module type, nested fixed children, empty groups, and cursor placement after
Tab and Shift+Tab.

Structural Markdown and Rust types now inherit node.content and node.edit-action through #node. The default move and
delete grants come from #node. Mixins still grant actions through #tag. The packaged terminal showed the paragraph and
Rust visibility hierarchies, and the CLI created a paragraph using node.content. Legacy CEL and template reads resolved
the same value without adding a text row to the inspector. The fast gate passed all 370 tests and the guest workspace
passed 155 tests.

The inspector reads action membership from the prototype hierarchy. A structural type can inherit @create-node with an
empty child-type selector. Rust and Markdown retain their plugin-defined child choices. Pressing p on children opened
tag.children (List<Node>) on both the Gauge instance and #rust.struct in the running browser. Removed the duplicate
properties index and retained direct inspection of user-defined properties with that name. The fast gate passed 109
core, 208 terminal and 56 CLI tests.

The enabled markdown-task package adds its #markdown.task mixin to #markdown.checkbox through a manifest declaration in
the shared markdown namespace. Every checkbox inherits an editable deadline. The terminal accepted a first date after
rejecting invalid input without writing. Disabling the package removed the declaration and preserved the stored entry.
Package regeneration reproduced the shipped manifests and components.

Corrected view mixin composition to use a prototype on the target type. In the running browser, Inventory supplies has
no assigned tags and Send the report has only #urgent and #review. Both inherit deadline through #markdown.checkbox.
Saving the first deadline preserved notes.md and its tag assignments.

Project-supplied fixed children have type #node. Pressing p on a concrete child opens that node, including a hidden Rust
child. In a tag declaration, p opens the named child’s defaults. In the terminal, editing the review child’s description
wrote to its own anchor and Esc restored the parent selection. Verified t on the checkbox type, deadline, @set-property
and its property argument: the targets were #markdown.checkbox, #property, #action and #argument.

A refresh cancels the draft or pending save when a fixed child loses its writable field. Child inspector titles use the
current display label. Pressing p on an assigned tag shows its reference fields. Pressing t opens its definition.

Final verification exposed three browser regressions. The browser now uses format declarations only when the package
matches the saved structure, lists source properties before view properties, and waits briefly for a competing sync
before checking the revision of an outline action. Terminal tests exercise rapid moves, editable deadlines and tag
inspection through their keyboard bindings.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Readers can reorder Markdown and Rust subtrees within a parent using Alt+j and Alt+k. Hosted agents submit the exact
move for approval. Moves preserve the subtree, its saved properties and references. The property inspector follows types
and tags, including plugin-defined properties.

The delegated final just check passed formatting, Clippy, 802 workspace tests, the build and recipe tests. The separate
guest workspace passed 155 tests, and both packaging tests passed. All 12 changed capabilities were checked against the
main OpenSpec catalog and the change was archived.
<!-- SECTION:FINAL_SUMMARY:END -->
