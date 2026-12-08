# Implementation tasks

## 1. Value ownership and membership

- [x] 1.1 Resolve inherited and owned values in `ardent-core`. Test a scalar and a list through first edit, explicit
      unset, an ancestor edit and a second descendant. Document value ownership in the README.
- [x] 1.2 Treat empty fixed choices as unrestricted in every consumer. Verify String, Boolean, Tag and Reference inputs,
      a required field, and a dynamic action selector with zero eligible targets. Update the picker documentation.
- [x] 1.3 Agree the versioned ownership encoding with the maintainer before changing `.ardent/`. Exercise reads of
      legacy project records, owned empty versus absent values, unknown-version rejection, and reopening after anchor
      recovery and a cache rebuild.
- [x] 1.4 Support schema 1 list declarations for each project scalar type. Verify item membership, order, duplicates,
      reference moves, required lists and the creation and editing paths.

## 2. Prepare and commit edits

- [x] 2.1 Collect typed declaration uses across configuration, child defaults and anchored entries. Test local and
      inherited readers, detached tags, orphaned entries, unselected references and separate same-name declarations.
- [x] 2.2 Implement rename and replace-or-cancel under the project lock. Verify stale preview rejection, literal
      strings, reference fingerprints, cancellation and recovery of a multi-file edit after interruption. Document the
      replacement prompt.
- [x] 2.3 Calculate and apply inheritance changes. Verify the count when descendants already own values, cancellation,
      zero affected entities and the off/on sequence including a node constructed while inheritance was off. Document
      that the change cannot reconnect existing entities.

## 3. Property controls

- [x] 3.1 Expose typed items in the viewer. Bind append to `a`, item edit to `e` and item deletion to `d`. Test
      project-tag and node-local declarations, a final owner, ordering, invalid items, cancellation, first and last
      items and a picker after reopening. Document the controls.
- [x] 3.2 Edit a node's assigned tags through their item rows. Test two removal and reapplication cycles, a second tag
      still providing the declaration, and a choice renamed while its saved use is hidden.
- [x] 3.3 Declare `@unset-value`, bind `x` inline and in the viewer, and route both through the owning writer. Exercise
      a stored field, source-backed optional property, scalar, list, required and read-only rows and a text editor with
      focus. Document the binding.
- [x] 3.4 Use the same effect preview from both entry points. Verify that a stale set of uses requires fresh
      confirmation and removal of the last fixed choice leaves saved values valid without a replacement.

## 4. Integration and review

- [x] 4.1 Run `just check-fast` during implementation and after the last review fix that changes code or test inputs.
      Exercise the rename, replacement, tag reapplication and inheritance warning in a reopened project.
- [ ] 4.2 Format changed Markdown with `just fmt-md`, validate with `openspec validate --all --strict` and read TASK-48
      back through Backlog. At finalization record the maintainer's passing `just check` after the final fix.

- [x] 4.3 Write schema 1 for all Ardent formats and verify recovery for each journal shape.
- [x] 4.4 Apply the local default through the owning writer on `x` and verify typed defaults and rejected defaults.

- [x] 4.5 Choose List before the scalar item type.
- [x] 4.6 Seed restricted lists on creation and show only current items when unfolded. Verify removal preserves the
      choices and check a previously saved list.
- [x] 4.7 Delete a project property with `d`. Verify cancellation, removal of its values and preservation of independent
      declarations.

- [x] 4.8 Display all list properties in brackets and verify deletion confirmation in a centered dialog from the viewer
      and inline.

## Workflow follow-up

- Archive the change and close TASK-48 in the implementation PR after its verification gate passes.

## 5. Integer bounds and composite value types

- [x] 5.1 Define the shared type settings interface, implement Integer bounds and retain them through declaration
      storage, creation and validation.
- [x] 5.2 Inspect, edit and clear type settings in the viewer. Reject conflicts with fixed choices and saved uses before
      publishing.
- [x] 5.3 Verify scalar and list bounds, both endpoints, clearing one bound, persistence and existing projects.

- [x] 5.4 Show errors in the bottom message bar across the browser and keep action rows visible while a property edit
      refreshes their availability.
