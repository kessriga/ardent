# TASK-43 implementation tasks

## 1. Describe action arguments and required declarations

- [x] 1.1 Add `#argument` and shared optional `allowed-values` to property and argument metadata. Test ordinary typed
      values, omitted versus empty rules, tag and qualified property declaration references, and inherited grants from
      two tags resolving to the same reference.
- [x] 1.2 Add required metadata to property and tag-application declarations. Cover inherited `root.name`, required
      children and applied tags, contextual name requirements and defaults. Verify required status grants no edit
      permission.
- [x] 1.3 Extend the format metadata and host to describe draft owners, qualified properties and constraints. Cover
      known legacy bindings, a scanner-only component, duplicate or unmapped entries and malformed metadata. Update
      `guests/README.md`.
- [x] 1.4 Update discovery, the agent instructions and the terminal inspector. Expose only `child-type` under
      `create-node.arguments`. Preserve grant provenance, availability and reference navigation. Document inspecting the
      selector and entering the new node's properties in the README.

## 2. Share candidate preparation and verification

- [x] 2.1 Extract the in-memory part of creation from source publication. Test a method with generated body children, a
      file-root insertion, a valid sibling renumbering, a second inserted sibling and an existing sibling absorbed by a
      heading. Compare old source bytes after each refusal.
- [x] 2.2 Support the marker and delimiter edits needed by the two formats. Exercise checked, unchecked and
      already-correct Markdown markers, existing Rust keyword handling and a rejected over-wide replacement. Verify the
      requested property again after rescan.

- [x] 2.3 Expose generic read-only action preview using the shared candidate verifier. Resolve outstanding properties
      recursively, preserve supplied values across partial previews, and return a verified candidate when complete.
      Exercise identical declaration IDs on distinct owners, defaults, invalid or stale bindings, cancellation and
      revision or permission changes before execution. Compare source, structure, views and configuration across
      previews.

- [x] 2.4 Prepare required authored values in the per-source tag view, include it in approval, and recover either
      publication phase. Test typed values, conflicting edits, preserved permissions and repeated recovery.

## 3. Ship Rust creation and property coverage

- [x] 3.1 Bind Rust creation inputs across the parent table to properties on their prospective owners, including
      source-backed values such as initializers. Preserve the supported insertions and their constraints. Check every
      offered pair against its resulting node and direct parent.
- [x] 3.2 Resolve field names and types in braced and tuple forms. Test union and first-field names independently, and
      preserve coverage of duplicate names, comments, separators, CRLF, receivers and empty signature parts.
- [x] 3.3 Fill in the Rust property table using qualified declarations and writable ranges. Round-trip each property
      through discovery, execution and sync, including enum variant tuple fields, bounds, const generic types and
      existing contextual exclusions. Update the Rust examples and docs for the supported source forms.

## 4. Ship Markdown creation and property coverage

- [x] 4.1 Implement the Markdown spec table and add fixtures for every offered pair, including nested headings, quotes
      and lists, file-start front matter and level-six headings. Verify new direct parentage, sibling preservation and
      exact surrounding bytes.
- [x] 4.2 Implement checkbox state editing and eligible heading title edits. Test nested and uppercase checkbox markers,
      a plain item containing a checked descendant, and ATX and setext headings. Verify direct heading-level edits and
      disabled property requests leave source untouched.
- [x] 4.3 Update the README with a create-checkbox then check-it example. Exercise it with the released guest packages
      and confirm the selected node path and checked value after sync.

- [x] 4.4 Bind Markdown creation inputs to declared properties, including text on a paragraph or the required first list
      item. Test checkbox defaults and derived heading level. Verify the parent table and direct parentage after sync.

## 5. Preview and execute reviewed plans

- [x] 5.1 Use the shared preview from the picker and hosted agent. Show the owner, description and constraints for
      outstanding properties. Test partial input and approval on both paths. Update the walkthroughs and agent
      instructions.
- [x] 5.2 Resolve dependent plan steps against fully initialized candidate bytes. Retest named-field edits, forbidden
      tuple-field renames, cancellation, changed permissions, stale revisions and failures after a committed step.
- [x] 5.3 Preserve selector-first CLI and plan shorthand through unambiguous property bindings. Compare both clients'
      required values and resulting source for a union, named and tuple fields, and a Markdown list or checkbox.

## 6. Verify the complete change

- [x] 6.1 Follow `guests/README.md` for native guest tests, package rebuilds and packaging tests. Verify the release
      packages and their metadata with the host integration tests.
- [x] 6.2 Run `just check-fast` after code or build-input changes during implementation and review. Format changed
      Markdown with `just fmt-md`, excluding Markdown snapshot inputs. Read the edited Backlog task through the CLI and
      run `openspec validate --all --strict`.
- [x] 6.3 At finalization, record the maintainer's passing `just check` after the last code fix, or run it if delegated.
      Verify the recorded outcome before checking the Backlog verification item.

## 7. Address manual testing feedback

- [x] 7.1 Declare offered and enabled on `#action`; group the property inspector by declaration owner.
- [x] 7.2 Show child types in an anchored dropdown with outline navigation. Use property circles in the creation form.
- [x] 7.3 Unify extension permissions under `final` and expose applied tags under `tags`. Exercise old configurations,
      final definitions, creation, and the rebuilt tag catalog.
- [x] 7.4 Keep dividers at the top level, pad the child-type dropdown and show action descriptions in both lists. Verify
      the rendered inspector, action menu and dropdown in terminal tests.

- [x] 7.5 Keep description previews to one line, wrap the full text on unfold and verify paging and argument metadata in
      narrow panes.

- [x] 7.6 Inherit the selected property's description on the value argument. Support project Tag properties and
      dropdowns for constrained property edits and creation fields. Verify both caller descriptions, selection,
      cancellation, and saved references.

- [x] 7.7 Align the borderless dropdown with the active value, including the `child-type:` field. Reject empty required
      values, match written children to named requirements, and check Rust creation against generic defaults, imports
      and destructured parameter bindings. Verify the review reproductions.

## Workflow follow-up

- Reconcile overlapping TASK-36 requirements against the latest canonical specs. Archive TASK-43's change with the
  implementation and finalize the Backlog record in the same PR.
