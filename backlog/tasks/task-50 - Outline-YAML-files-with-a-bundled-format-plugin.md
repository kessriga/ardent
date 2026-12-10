---
id: TASK-50
title: Outline YAML files with a bundled format plugin
status: Done
assignee:
  - '@codex'
created_date: '2026-12-09 14:40'
updated_date: '2026-12-10 16:36'
labels: []
dependencies:
  - TASK-51
references:
  - openspec/specs/outline/spec.md
  - guests/README.md
  - >-
    backlog/decisions/decision-8 -
    Run-format-plugins-as-WebAssembly-components.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/computed-node-properties/spec.md
  - openspec/specs/outline-browser/spec.md
  - openspec/changes/archive/2026-12-10-task-50-yaml-format
type: feature
ordinal: 50000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Readers need to navigate YAML configuration by key and inspect individual entries in a sequence. Sequence items can
contain identical values. Each needs its own node path, and readers need a way to recognize an item while its children
are collapsed.

### List positions and labels

`#system.node` declares an optional presentation `label`. An empty label uses the ordinary outline label. The intrinsic
`name`, node path and fingerprint are independent of the presentation. Existing `$label` templates continue to read the
ordinary outline label.

`#utils.li` supplies a read-only integer `index` and an `item-label` template of `$name.$index`. Its default
presentation is `${item-label}`. Count list items in source order starting at one, including a singleton. Apply the same
convention to YAML sequence items and Markdown list items.

`#utils.labeled` supplies a configurable `key-name` and a CEL property `key-value` that reads the scalar content of the
uniquely matching direct child. A project tag such as `#service` composes both utility tags, sets `key-name` to `name`,
and sets its presentation to `${item-label}: ${key-value}`. For `- name: api`, the first row reads `item.1: api`. Moving
the `name` field within that mapping preserves the displayed value. A missing, ambiguous or nonscalar match falls back
to `item.1` and exposes the reason in the inspector.

CEL receives direct `children` in source order. `children[1]` selects the second child. After insertion, deletion or
reordering, the same expression reads the child now at that position. The tag's key lookup examines direct children
only.

### Tag browser and settings

Group the tag browser by namespace using its declared spelling, for example `system`, `utils` and `markdown`. Use
`project` for unqualified project tags. Plugins sharing a namespace contribute to one group. In settings, list `system`
and individual plugin names so readers can configure each provider.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 With the bundled YAML plugin enabled, readers can sync and browse both .yaml and .yml files.
- [x] #2 Mapping keys label nodes. Selecting a key shows its YAML source, including any nested entries.
- [x] #3 Sequence items have distinct node paths in source order. Each mapping item groups its own fields.
- [x] #4 Outline fixtures cover root and nested sequences, repeated scalars, and mappings in block and flow syntax.
- [x] #5 A documented example shows sequence labels and node paths before and after inserting or reordering an item.
- [x] #6 YAML and Markdown list items expose a one-based index and display item.1 even in a one-item list.
- [x] #7 Changing a presentation label preserves the intrinsic name, node path and fingerprint.
- [x] #8 CEL exposes ordered direct children. Deleting the first child makes children[1] select the former third child.
- [x] #9 A service shows item.1: api when name is its second field. Switching key-name to id uses the id value.
- [x] #10 A missing, ambiguous or nonscalar summary falls back to the item label with a reason in the inspector.
- [x] #11 The tag browser groups by namespace. Settings list system and each plugin separately.
- [x] #12 Users define #service in project configuration and explicitly assign it to individual YAML items.
- [x] #13 A test opens the YAML example in examples/ and checks both rows: tagged `item.1: api` and untagged `item.2`.
- [x] #14 An alias is a leaf at its source location, including when it refers to an enclosing collection.
- [x] #15 Selecting `api: *base` previews that line. The fields of `defaults: &base` appear only under `defaults`.
- [x] #16 One document sits under the file root even with ---. Multiple documents use document.1, document.2, and so on.
- [x] #17 The outline, inspector, CLI and agent use the same property action to edit written Rust bodies and YAML scalar
      entries or items. Collections and aliases offer no scalar edit. Removed verbs cannot execute, and previously
      disabled edits stay disabled.

- [x] #18 Show direct checkbox progress with utils.check-counter. Plain lists keep their ordinary labels. Tag formulas
      replace top-level computed rules without migration.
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
Follow the linked OpenSpec checklist. Build and package the YAML guest, add the shared list and label declarations,
extend CEL inputs, update catalog and settings grouping, then verify the checked-in example and run the project gates.

Review fixes: preserve YAML key identities and multiline ranges; save raw inspector templates; resolve dependencies by
declaration and show typed results or local errors; enforce effective writability and allow type label extensions;
preserve YAML expression tags in settings and rename. Verify the saved example, rebuilt component, and project fast
gate.

Use set-property system.node.content for Rust function bodies and written YAML scalar entries and items. Retire the old
action and CLI aliases, honor persisted disabled-action settings, and exercise discovery, preview, save, stale edits,
and reopening through the packaged formats.

Resolve system.node.edit-action on each instance after source edit discovery and disabled-action filtering. Display that
value in the inspector and use it for the outline shortcut. Check collection, scalar, and disabled scalar instances.

Show providers as the first Settings rows. Use the bundled YAML scanner for project configuration so mappings and list
items unfold and preview their own source, including when YAML is disabled for tracking. Verify folding, navigation,
refresh and return.

After TASK-51 merges, reuse single-file browsing for both configuration files. Cycle S from the original selection to
Project Settings, User Settings and back. Esc returns directly. Keep each scope’s provider groups and use the real file
for p, edit-action and scope-specific save validation. Settings nodes do not store annotations.

Keep the project explorer visible and navigable beside both settings scopes. Verify switching scopes, live file-list
refresh, opening a project file, and returning to the original selection in the terminal.

Move checkbox progress to a utils.check-counter mixin on Markdown lists. Remove top-level computed configuration,
exact-path evaluation and saves. Verify direct checked and total counts, nested isolation, refresh after editing, and
standalone browsing.

Keep checklist counts as CEL fields, rename the total to item-count, and apply a string template on Markdown checklists.
Show the effective authored template or formula when inspecting a property in the outline or in the tag catalog.

Remove the when property from #system.property and use normal inherited property rows for formula and template,
including empty values.

Show the unexpanded label template on the selected property row in the modal and inline inspector. Keep the resolved
label on the outline and when the property cursor moves away.

Move the optional target tag onto the Reference value type for scalar and list properties, preserve existing
declarations, and verify editing, target selection and validation.

Remove the template metadata field. Show the effective unexpanded text on every selected interpolated string property
and the resolved text off the cursor. Verify node and tag inspection and preserve CEL formula metadata.

Expose the one-based list position through the Rust-backed CEL function listPosition(node). Use it in the index
declaration, rebuild the embedded evaluator, and verify numbering and formula inspection.

Expose optional format-plugin functions on CEL nodes. Bind heading level to the Markdown export, preserve source readers
and heading creation, and test the formula in the inspector and in project calculations after refresh.

Declare Range with integer start and end fields. Store the validated half-open range as a YAML scalar. Give
system.node.source-range a sourceRange(node) formula. Unfold composite values in both property views, keep the parent
edit key inert, and save validated field edits together through the existing writer. Verify range round-trips, CEL field
access, read-only offsets and both keyboard paths.

Address the four Range review findings. Verify unwritten Rust slots, constrained field choices, editor key hints and
declaration navigation with regression tests and the review gate.

Time the full gate and isolate repeated WebAssembly compilation. Keep every test and gate stage enabled, verify a full
run under 20 minutes, then archive the OpenSpec change.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Implemented the YAML release component and tag-driven labels. The tracked service example displays item.1: api and
item.2 after reopening. Tests cover changing the summary key to id, clearing the label, preserving the anchor, aliases,
and both document layouts. The WASI scanner accepted 88 YAML files. All 169 guest tests and doctests and both package
tests passed.

The fast gate passed 571 Rust tests and the install recipe, including release-package resolution, sync and terminal
folding. Strict OpenSpec validation passed. The remaining verification item is the maintainer’s final just check before
archiving the change.

Fixed the nine review findings. YAML mapping keys keep distinct paths after reordering, and block scalar previews retain
significant line endings. The inspector edits raw labels, rejects stale saves and shows formula errors on the affected
rows. Tag formulas use the declaring tag’s scope and check result types and constraints. Derived computations are
read-only. Format tag extensions can supply labels. Settings and tag renames preserve tagged YAML expressions. Verified
with just check-fast (577 Rust tests and the install recipe), 172 guest tests and doctests, both packaging tests, a scan
of 88 tracked YAML files, and strict validation of all 16 OpenSpec items. The maintainer’s final just check remains
pending.

Unified scalar and body editing under set-property system.node.content. The browser and inspector edit YAML values and
Rust bodies through the same property writer as the CLI and agent. Earlier content verbs are rejected; stored
restrictions still apply. The verified fast gate passed 581 Rust tests and the install recipe. All 175 guest tests and
doctests, both packaging tests and strict OpenSpec validation passed. Terminal tests exercised both entry points, and
packaged CLI tests covered quoted scalars, aliases, containers, stale revisions, nested Rust bodies and LF/CRLF/CR block
values. The full finalization gate remains pending.

The outline edit key and its hint read the resolved edit-action shown in the node inspector. Checked all bundled formats
and the Markdown task view. Tests cover a disabled YAML scalar beside an enabled one, Rust receivers and bodyless
signatures, and a Markdown checkbox with an independent deadline editor.

Settings opens with system selected and the plugins alongside it. The bundled YAML component outlines each provider’s
configured keys and list items, including in projects that track other formats. The example now shows the YAML plugin’s
file patterns. Verified navigation and return in the terminal using the example configuration.

Integrated TASK-51's single-file browser for Project Settings and User Settings. Provider groups retain the underlying
YAML nodes and source ranges. Saves validate the selected configuration before replacing its file. Opening a missing
user configuration shows its path.

Both settings scopes keep the project explorer available. A terminal regression opens settings, observes a newly tracked
file in Explorer, then opens that file in the project outline.

Markdown list progress now comes from the read-only counts on #utils.check-counter. The shift-log terminal regression
changed list [2/3] to list [3/3] after saving a checkbox. Project and standalone tests cover refresh, nested and plain
lists, and unrelated checked declarations. Both settings scopes reject the former top-level computed key. The fast gate,
guest packaging tests and strict OpenSpec validation passed.

Renamed the total to item-count. Inspect either counter on #utils.check-counter to see its authored CEL. A terminal
regression opens the shift-log list, follows label with p, and reads the literal template. A separate condition keeps a
plain list’s ordinary label, type and node path. Verified the raw expression on project and standalone lists and in the
tag catalog.

The final just check-fast run and strict OpenSpec validation passed. Terminal smoke tests also followed both the
standalone label and the project tag-catalog formula with p.

Removed the inspector filter that suppressed declared fields without a supplied value. A terminal check on
utils.labeled.key-name showed empty formula, template and target-tag rows. Unrestricted arguments now show an empty
allowed-values row. Removed system.property.when from the built-in declarations.

Selecting label in the inspector shows its effective template. In both the shift-log terminal regression and a
standalone Markdown browser session, moving away restored the resolved value and pressing p still opened the template
details.

Reference and List<Reference> expose target-tag under value-type. The inspector omits it from String and Integer
declarations. Both project and node-local declarations read the earlier sibling spelling. The system-tag migration
preserved a detached entry and its comment, and a second run changed zero files.

Removed system.property.template. A terminal check on a project-defined caption showed Ready $name on focus and Ready
sample.md off focus in both the modal and inline views. Property details retain formula. The checklist terminal
regression also verifies the literal label and the absence of the template field.

The index property now uses listPosition(node). The terminal test inspects the formula on a nested Markdown item. The
YAML and Markdown tests verify read-only indexes and refresh after source edits.

Markdown now exports markdown.headingLevel(node). The heading level declaration shows that CEL formula in the property
inspector. Terminal and project integration tests cover inspecting the formula, calling it on descendants, refreshing
after a heading edit, and reporting calls on the file root.

Range properties persist in YAML as start..end. Unfold to inspect start and end. The composite row has no edit action. A
writable field edits both endpoints in one draft through the owning writer. The source-range declaration exposes
sourceRange(node) and supplies read-only byte offsets. Verified the modal and inline inspector, a real terminal save
from 12..27 to 40..50, typed CEL reads after a source edit, and guest tests.

Range review fixes preserve the insertion point for unwritten Rust syntax while leaving its source-range unset. Either
endpoint offers declared whole-range choices. The editor shows the active Vim and preview controls, and p on a field’s
value-type opens system.property.value-type.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Implemented the bundled YAML plugin, explicit tag-based labels, editable YAML scalars, settings browsing, inspectable
CEL formulas and Range fields. Archived the OpenSpec change and reconciled the overlapping source-action requirement.

The delegated final just check passed in 6m 13s with existing build artifacts and in 17m 23s with an empty Cargo target
directory and Ardent cache on the same machine. Both runs passed 1,104 workspace tests and all 11 recipe tests,
formatting, Clippy and the build. The separate guest workspace passed 178 tests. All 16 OpenSpec validation items
passed.

Profiling traced the long runs to Wasmtime compiling real components with an unoptimized Cranelift. Optimizing
third-party dependencies in the test profile reduced a measured cold CEL load from 251s to 11.3s. Two terminal tests now
wait for the intended dialog or saved source to appear before sending the next key.
<!-- SECTION:FINAL_SUMMARY:END -->
