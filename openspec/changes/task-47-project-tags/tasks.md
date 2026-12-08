# Tasks

## 1. Resolve the project catalog and hierarchy

- [x] 1.1 Carry package identity through catalog loading into core. Test unused project and plugin tags, shared
      namespaces, and a format whose package name differs from its namespace.
- [x] 1.2 Read explicit project tag types, default older declarations to `system.tag`, and resolve both type and
      additional tags. Cover a project hierarchy, a structural type, `system.root`, missing types and mixed-edge cycles.
      Document explicit types and optional colors in the README.
- [x] 1.3 Accept eligible catalog IDs in the shared assignment editor and writer. Verify that appending a plugin tag
      preserves node type, existing tag order, source bytes and plugin-owned property storage after reopening.

## 2. Add searchable completion to dropdowns

- [x] 2.1 Add the positive personal browser setting for visible suggestions. Check the default of seven, a limit of
      three and rejection of invalid input. Document the setting with a working configuration example.
- [x] 2.2 Route typing and navigation through completion in every dropdown, including child-type selection, required
      fields and property/list editors. Test plain j/k, Ctrl+j/Ctrl+k, arrows, Enter, Esc, no matches, and scrolling
      past seven results. Update the README key descriptions.
- [x] 2.3 Render full tag names and match with either spelling of the prefix. Verify that typing `markdown.ch` and
      `#markdown.ch` finds the same qualified tag in property and creation fields, while restricted choices stay
      restricted.

## 3. Create and assign tags from the outline

- [x] 3.1 Implement the shared host preview and save for tag creation, including optional assignment. Test required
      fields from the chosen type, duplicate names, cancellation, stale inputs and interruption between config and view
      writes.
- [x] 3.2 Open the tag outline with configurable default `T`. Test folded package groups, unused tags, returning to the
      source selection, and `o` and `p` on project tags. Verify that adding a property there makes it visible on a
      tagged node. Document browsing and creation.
- [x] 3.3 Bind `t` on a node to the inline draft. Test an exact existing match, `#reviewer` beside `Create #review`,
      accepting the default type, choosing another type, and cancelling at a required field. Check immediate display and
      reopen persistence. Document both assignment paths.

## 4. Rename and delete project tags

- [x] 4.1 Enumerate typed uses by declaration identity across project settings and stored entries. Test counts for
      multiple fields on one entity, scalar and list Tag values, child defaults, and hidden and orphaned values. Exclude
      literal strings and unrelated owners.
- [x] 4.2 Connect project tag name editing to a recoverable rename. Test duplicate-name rejection, qualified key
      remapping, type links, and surviving values after reopening and reapplying a detached tag.
- [x] 4.3 Connect `d` to a counted confirmation and recoverable deletion. Test zero and nonzero uses, cancellation, a
      changed use count, direct type fallback, preserved indirect type links, and fresh values after same-name
      recreation. Exercise interrupted publication and retry. Document how deletion differs from detaching an
      assignment.

## 5. Expose tag creation to the hosted agent

- [x] 5.1 Use the reader's host operation in agent discovery, preview and approved execution. Verify creation with the
      default type and a custom type with required fields. Test dismissal, a stale plan and repeated submission.
      Document a request and its review in the README.

## 6. Verify the integrated change

- [x] 6.1 During implementation and review, run `just check-fast` after code or test-input changes, including the last
      fix. Format changed Markdown with `just fmt-md`, validate OpenSpec with `openspec validate --all --strict` and
      read the updated task through Backlog.
- [ ] 6.2 At finalization, record the maintainer's passing `just check` after the final fix in TASK-47 before marking
      its verification item complete.

## 7. Apply feedback from terminal testing

- [x] 7.1 Put Create first, unfold Project and scroll to the new draft, and show the rename cursor.
- [x] 7.2 Offer project properties in the name dropdown and copy the selected definition onto the current entity.
- [x] 7.3 Use modal confirmations for destructive edits and verify cancellation and confirmation.

## 8. Apply feedback from property viewer testing

- [x] 8.1 Show a single tag marker in viewer titles and open Add Property with an empty editable Vim Insert field.
- [x] 8.2 Include built-in, enabled package, project, computed and node-local properties. Persist independent copies of
      host value types and lists on nodes and tags. Verify type and value round trips.
- [x] 8.3 Delete copied declarations from their owner's list or property details. Verify confirmation, cancellation and
      preservation of the original definition.
- [x] 8.4 Show property and action markers by inheritance, sort each source group by kind and full ID, and verify
      outline selection.
- [x] 8.5 List each entry's direct property declarations as leaves and verify folding and inspection.

## 9. Qualify built-ins and edit declared tags

- [x] 9.1 Open the tag picker with `a` on a tag definition's `tags` row and persist the selected prototype.
- [x] 9.2 Qualify built-in tags, property keys and plugin declarations with `system.` and release the old short names.
- [x] 9.3 Provide a project migration and verify preservation of unrelated values and handling of conflicts.

## Workflow follow-up

- Reconcile the task-36 hierarchy delta with the final main spec before archiving TASK-47 in the implementation PR.
- Validate the archived specs and record the final outcome in Backlog.
