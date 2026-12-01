---
id: TASK-29
title: Let tags define required children and fix the Rust function outline
status: Done
assignee:
  - '@codex'
created_date: '2026-11-30 22:14'
updated_date: '2026-12-01 20:46'
labels: []
dependencies:
  - TASK-28
references:
  - openspec/changes/archive/2026-12-01-task-29-tag-defined-children
  - >-
    openspec/changes/archive/2026-12-01-task-29-outline-visibility-and-property-values
  - openspec/changes/archive/2026-12-01-task-29-inspect-required-children
  - openspec/changes/archive/2026-12-01-task-29-group-node-properties
  - openspec/changes/archive/2026-12-01-task-29-rust-where-predicates
  - openspec/changes/archive/2026-12-01-task-29-rust-body-preview-indent
  - openspec/changes/archive/2026-12-01-task-29-rust-function-preview-indent
  - openspec/changes/archive/2026-12-01-task-29-relative-source-previews
  - openspec/changes/archive/2026-12-01-task-29-edit-property-visibility
  - openspec/changes/archive/2026-12-01-task-29-edit-tag-presentation
  - openspec/changes/archive/2026-12-01-task-29-remove-declaration-hints
  - openspec/changes/archive/2026-12-01-task-29-color-tag-references
  - openspec/changes/archive/2026-12-01-task-29-distinguish-child-names
type: feature
ordinal: 29000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Tags can supply named direct children and properties. Each tag controls whether users can extend its own declarations.
The Rust format plugin supplies five named children on rust.fn. Other tags applied to a function can add their own
children and properties, including children with no corresponding Rust source.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Applying a tag supplies each named direct child, even when the child has no source.
- [x] #2 #tag declares independent Boolean properties allow-custom-children and allow-custom-properties.
- [x] #3 Each flag permits or rejects user additions of its kind to its own tag definition only.
- [x] #4 rust.fn sets both flags to false and contributes exactly five children, even on fn ping() {}.
- [x] #5 Rust groups are generic-params, params, return, where and body. Each previews its source or is empty.
- [x] #6 Applying #review can add a sixth child and a reviewer property without changing the Rust source.
- [x] #7 Examples demonstrate the composed function and use its new node paths.
- [x] #8 Empty Rust parts can be hidden while their node paths remain available.
- [x] #9 The property viewer unfolds a type value and each assigned tag with l and folds them with h.
- [x] #10 Unfolding a declared child shows its effective properties even when the outline hides it.
- [x] #11 Unfolding a node tag shows its contributed values and children. The t key inspects the tag definition.
- [x] #12 Foldable property rows use one arrow and scalar leaves use one circle.

- [x] #13 The top-level row and tag-group row show and edit the same supplied value.
- [x] #14 Function where clauses list selectable predicates in order, and local items belong to their predicate.
- [x] #15 Rust body previews align both braces and preserve relative indentation and source navigation.
- [x] #16 Whole Rust function previews preserve indentation relative to their first source line.
- [x] #17 All source-backed node previews handle indentation independently of their format or tag.
- [x] #18 Editing visible on a project-owned declaration persists and updates inline rows across the project.
- [x] #19 Edit descriptions, colors and empty-node defaults. The example reviewer appears inline.
- [x] #20 Use assigned tag colors in the viewer and keep read-only inline properties gray.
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
Implement the linked OpenSpec tasks in order: extend tag definitions, update the format host and Rust scan, compose
project children and update examples, then run the project verification gate.

Add inherited show-when-empty, configure the five Rust function parts, filter empty parts in the browser, and expand tag
values in the property inspector. Verify navigation, source previews and stable node paths.

Resolve declared children against the selected node, expose their properties in the viewer, document what the two lists
mean, and verify a hidden Rust child in the terminal.

Group effective node values by contributing tag, move tag definitions to a dedicated t action and use one disclosure
marker per row. Verify folding, editing and returning from definitions.

Keep every supplied value in the top-level list. Show the same value again when its type or tag is unfolded, and verify
that editing from either row persists.

Represent each function where predicate as an ordered Rust node. Check compound bounds and nested declarations, update
the example and rebuild the Rust package.

Align Rust function body previews with their opening brace. Verify relative indentation, source styling and cursor
movement with the shift-log example.

Use the starting line of a Rust function to align its full preview. Check the nested entries function and file view.

Replace tag-specific source indentation with a rule based on the selected source range. Verify the Gauge structure,
another format, file previews and cursor behavior.

Edit inline visibility on project-owned property declarations in the browser. Preserve YAML and inherited ownership, and
verify editing, save, refresh and reopening.

Extend declaration editing to descriptions, tag colors and empty-node defaults. Verify ownership, project overrides,
live presentation and the example reviewer.

Color tag references throughout the property viewer and match inline property styling to editability.

Keep anchors and references stable while tag assignments are unreadable and when source-backed parents with empty
fingerprints move. Track authored view fields when filtering empty nodes. Cover all three review cases with regression
tests.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The Rust scanner currently puts individual generics, inputs, a written return and nested items directly under the
function. Moving them changes existing node paths. The proposal keeps source order and aligns scan, tag and property
indices. The maintainer confirmed that an applied project tag supplies a missing empty child, that both permissions
belong to the tag being extended, and that 0.0.0 can change paths with corresponding example updates.

The maintainer added a required where child between return and body so a local item inside a where clause has a
source-backed parent.

The maintainer confirmed that empty parameter lists and blocks should be hidden. A written unit return, a body
containing a comment or a visible child still has content.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Each tag controls extensions to its own children and properties. Rust functions have five stable part paths. The browser
hides empty parts and shows the effective visibility of each child. Both property rows edit the same supplied value. The
t key opens the tag definition. Readers can select individual where predicates and their nested declarations. The Source
pane determines relative indentation from the selected source range for every format. In the browser, Gauge’s comment,
attribute, declaration and closing brace aligned at column zero, with its fields at four. A nested Markdown item showed
two spaces of continuation indentation. Both file previews kept their original layout. The example shows Ada inline by
default. Editing the declaration changes inline visibility across the project. Readers can add or clear descriptions,
preview and save a tag color and override empty-node defaults. A project override on rust.params revealed the empty
parameter list after reopening. A node-specific false value kept the other list hidden. Tag references now keep their
color in the property viewer, including wrapped lists. Child names use the ordinary row color even when they match a
tag. Markdown checkboxes appear gray as soon as inline properties open. Sync preserves child anchors and references when
tag assignments are unreadable or invalid. A note on a renamed Rust predicate keeps its child path through a cache
rebuild. Ambiguous moves keep their previous paths for confirmation. In the terminal, an empty body appeared with a
stored deadline or note and disappeared when the entry was removed. All 194 fast tests passed. At the maintainer’s
request, `just check` ran after the final test fixes. Formatting, Clippy, the workspace build, all 467 workspace tests
and all 11 recipe tests passed. The separate guest workspace passed 89 tests, and both packaging tests passed.
<!-- SECTION:FINAL_SUMMARY:END -->
