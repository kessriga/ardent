# Tasks

## 1. Resolve declarations and values

- [x] 1.1 Add `property.inherit-value` to core declaration metadata and project member parsing. Test Boolean validation,
      the true default for existing members and a false value on a user declaration.
- [x] 1.2 Use that policy in the shared value lookup and inspector. Verify an open function with a final type, a final
      assigned tag, separate descriptions, a named child default and inherited action grants.
- [x] 1.3 Document the declaration/value distinction in the README with the `rust.fn` and `parse` example. Verify the
      inspector rows and availability check agree with the example.

- [x] 1.4 Store typed prototype values under `tag-definitions.<id>.fields`. Verify tag edits and clearing, both
      inheritance settings, lookup through assigned tags, and independent instance values.

## 2. Store declarations on tags and nodes

- [x] 2.1 Add the optional local declaration mapping to the project tag view entry. Round-trip a legacy entry, an empty
      property and two same-name properties with different owners. Verify unrelated plugin entries keep their existing
      shape.
- [x] 2.2 Resolve local declarations during load, edit and sync. Verify a rename, cross-file move, cache rebuild and
      orphan recovery preserve the entry ID, declarations and values. Test that an orphan supplies no rows to other
      nodes.
- [x] 2.3 Implement a project-locked save for the inspected owner. Test project tags, eligible plugin extensions and
      first save on a node. Verify stale targets, duplicate names, ambiguous entries and final owners leave the
      destination intact.
- [x] 2.4 Support fixed typed choices and tag-restricted reference targets in both forms of declaration. Verify direct
      and inherited matches, rejection after a target loses its tag, persistence across reopening and continued use of
      existing allowed-value lists.
- [x] 2.5 Document the configuration and per-node YAML forms with examples. Load those examples and verify a local value
      and a tag value with the same name can be edited independently.

## 3. Add the property viewer interaction

- [x] 3.1 Declare the argument-free metadata action and bind `o` in the viewer. Test a node with an inherited row
      selected, a nested tag viewer, a final owner and the existing outline child-creation binding.
- [x] 3.2 Render and focus the declaration draft last in the owner's group, including an empty or folded group. Test
      required fields, restrictions, cancellation, duplicate diagnostics and the placement of the saved row after
      refresh.
- [x] 3.3 Add the reader workflow to the README. Verify it in a terminal test that declares `review-note` on `parse`,
      reopens the project and confirms a sibling and the source bytes are unchanged.

- [x] 3.4 Edit project and node-local declaration settings in the viewer. Preserve existing values when a proposed
  restriction conflicts. Cover inheritance changes, read-only fixed choices and reference target tags.
- [x] 3.5 Show references as pink target names and reveal each selected address in the viewer and picker.

## 4. Integration checks

- [x] Track project configuration Reference values and fixed choices, including unselected choices. Verify first save,
      rename, recovery after cache removal, and a verified sibling reorder.

- [x] 4.1 Run `just check-fast` during implementation and after the last review fix. Format changed Markdown with
      `just fmt-md` and validate with `openspec validate --all --strict`. Verify the Backlog record through the CLI.
- [x] 4.2 At task finalization, record the maintainer's passing `just check` after the final changes, or run it if
      delegated. Check the Backlog verification item only after that result.

## Workflow follow-up

- Archive this change in the implementation PR and update TASK-44 with the verified outcome.
