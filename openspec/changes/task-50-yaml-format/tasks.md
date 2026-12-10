# Tasks

## 1. YAML scanner and package

- [x] 1.1 Add the YAML grammar and format guest to the guest workspace. Verify that the component builds for the
      existing WASI target and advertises both file extensions through the scanner interface.
- [x] 1.2 Emit source ranges, labels and scalar content for mapping entries and sequence items. Add fixtures covering
      nested and root sequences, repeated scalars, block and flow forms, quoted keys, empty scalar values and multiline
      content. Verify the resulting node paths and selected source slices.
- [x] 1.3 Handle aliases and document boundaries. Test a recursive alias, an empty file, a marked single document and
      adding or removing a second document. Check both the resulting paths and the source preview.
- [x] 1.4 Rebuild the release package following `guests/README.md`. Register it with CLI release discovery, installer
      and update handling. Extend recipe and CLI integration coverage to check install, enable, sync and browse on a
      fresh project and update on an existing one.

## 2. Shared declarations and list positions

- [x] 2.1 Declare `system.node.label` and load the shared utility mixins through tag resolution. Test both release
      formats enabled together and individually. Check that each utility property has one qualified owner and that a
      project's `#service` composes both mixins.
- [x] 2.2 Supply list indexes to the inherited declarations on YAML items, Markdown items and checkboxes. Test mixed
      items, a singleton, a nested list, folding and reorder. Assert the integer index, presented text, node path and
      existing checkbox state.
- [x] 2.3 Document the intrinsic name, ordinary label and presentation template in the README. Check the example for
      `$name.$index` against the singleton browser fixture.

## 3. CEL and label presentation

- [x] 3.1 Extend the CEL input analyzer, bindings and serializer with ordered direct children, intrinsic names and
      resolved scalar inputs. Rebuild the embedded evaluator. Test indexing after a deletion, out-of-range diagnostics
      and existing descendant formulas under the input and fuel limits.
- [x] 3.2 Evaluate inherited formulas and string templates on the receiving node. Test changing the configured key,
      moving it beneath another mapping, missing and duplicate matches, collections and cycles. Check the fallback and
      diagnostic as well as an independent successful formula.
- [x] 3.3 Render resolved labels and preserve the ordinary label in templates. Test a `$label` template, clearing the
      effective presentation and removing the tag. Verify that selection, references, source ranges and fingerprints
      remain intact after presentation-only changes.

## 4. Catalog and settings

- [x] 4.1 Group catalog rows by literal namespace. Update TUI and agent scenarios for the lowercase `project` group and
      two packages in `markdown`. Verify fold, sort, create, inspect, rename and return navigation using the original
      full IDs.
- [x] 4.2 Provide the settings provider list with `system` and separate plugin names. Verify that selecting
      `markdown-task` targets its settings even though it shares a namespace with `markdown`. Update the README
      walkthrough to match both lists.
- [x] 4.3 Show providers as top-level rows and unfold their settings with the bundled YAML plugin. Check nested
      mappings, lists, tagged values, empty packages and navigation across refresh.
- [x] 4.4 Cycle from the original selection through Project Settings and User Settings. Use the embedded single-file
      browser for inspection and editing, validate each save in its own scope, and cover a missing user configuration.

## 5. Example and integration

- [x] 5.1 Add a tracked YAML example, project tag declaration and saved explicit assignment under `examples/`. Test
      opening the real example with the release components. Assert the tagged `item.1: api`, untagged `item.2`, scalar
      preview and saved assignment after reopening.
- [x] 5.2 Document and test the sequence paths before and after insertion or reorder and the single-to-multiple-document
      transition. Verify that the documented source file, paths and rendered labels match the fixtures.
- [ ] 5.3 Use `just check-fast` during implementation and review. Format changed documentation with `just fmt-md`, read
      the Backlog task through the CLI and validate the specs with `openspec validate --all --strict`. Record the
      maintainer's final `just check` result once review is complete and the gate passes.

## 6. Source content editing

- [x] 6.1 Route Rust body edits and YAML scalar edits through one source property writer. Remove the dedicated content
      action from discovery, CLI commands, editor, agent plans and plugin contracts.
- [x] 6.2 Preserve earlier disabled-action restrictions. Verify stale revisions, scope, styles, scalar rediscovery,
      container and alias refusal, and Rust body layout and nested nodes.
- [x] 6.3 Rebuild and verify the guest packages, update the guides, and run the fast gate and strict OpenSpec
      validation.
- [x] 6.4 Resolve each node’s `edit-action` against its enabled source edits. Use the same value in the outline and
      property viewer. Cover YAML scalars and containers, Rust primary edits, Markdown headings and checkbox properties.

## 7. Tag-based checklist progress

- [x] 7.1 Declare direct checkbox counts on `#utils.check-counter`, use them in the Markdown list label and verify
      nested and mixed lists, ordinary labels for plain lists and refresh after toggling a task.
- [x] 7.2 Remove the top-level `computed` configuration, exact-path evaluator and writer. Preserve tag formula inputs,
      work limits, diagnostics and the independent source and stored property editors.
- [x] 7.3 Update the example and reader documentation and verify the fast gate and strict spec validation.

- [x] 7.4 Expose the `item-count` and `checked-count` CEL formulas in property inspection and show the unexpanded label
      template on a Markdown checklist. Verify access from the list and the tag catalog.

- [x] 7.5 Expose Markdown heading level through an optional format function, display the CEL call in the inspector and
      verify project formulas against refreshed Markdown source.

## 8. Range fields

- [x] 8.1 Declare the Range type, validate and round-trip its scalar spelling, and expose its integer fields in CEL.
- [x] 8.2 Supply the source range through the host formula and distinguish absent ranges from empty spans.
- [x] 8.3 Unfold composite values and edit writable fields in the inspector. Verify inert parents, draft validation,
      persistence and read-only source fields.
- [x] 8.4 Verify unwritten Rust slots and empty files, whole-range choices, editor hints and navigation from a field to
      its value-type declaration.

## Workflow follow-up

- Archive the change with the implementation and update TASK-50 in the same PR after final verification.
