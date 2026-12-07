# Implementation tasks

## 1. Describe and verify a placement

- [x] 1.1 Add ordered direction and sibling-path arguments to the shared action model. Test valid arguments, missing
      arguments, invalid directions and effective move grants, including a disabled action on the source.
- [x] 1.2 Add the optional format interface and host validation. Test a scanner-only component and malformed proposals
      that exceed bounds, overwrite a neighbor or drop a descendant.
- [x] 1.3 Build a candidate and verify the requested permutation against its rescan. Test first and last positions, an
      already satisfied placement, identical labels, positional descendants and rejection of self, root and
      out-of-parent destinations.

## 2. Support both packaged formats

- [x] 2.1 Implement and test ATX and setext section extents and mixed Markdown blocks at the root and inside each
      supported container. Verify that moves preserve unoutlined content, front matter placement, block separation and
      heading parentage.
- [x] 2.2 Cover ordered, unordered, nested and checkbox items, both forms of code block, pipe tables and quoted content.
      Verify indentation, marker ownership, CRLF and end of file with byte comparisons and rescanned outlines.
- [x] 2.3 Implement and test mixed Rust declarations at file and module scope and inside function bodies, traits, both
      kinds of impl and extern blocks. Include an annotated method and nested declarations. Check attached syntax and
      untouched neighbors.
- [x] 2.4 Cover named and tuple fields, unions, enum variants and their fields, parameters, generics, where predicates
      and inner and outer annotations. Test first and last positions with and without trailing commas, and rejection of
      invalid receiver placement.
- [x] 2.5 Document the supported placements in the guest guides and rebuild the packaged guests according to
      `guests/README.md`. Verify the packaged Rust and Markdown components expose the tested behavior through the host.

## 3. Preserve saved data and publish the action

- [x] 3.1 Apply the verified old-to-new path map to original anchors, tag assignments, action restrictions and incoming
      references before ordinary resolution. Test path swaps, repeated names and descendants, and inspect persisted view
      IDs, inline references, reference metadata and backlinks after reopening.
- [x] 3.2 Stage affected source and view revisions under the project lock. Implement recovery before sync and subsequent
      actions. Test precommit rejection, interruptions across publication steps, identical source bytes with different
      deadlines, repeated recovery and a conflicting external edit.
- [x] 3.3 Wire revision-bound discovery and execution into the shared host and CLI. Exercise the documented before/after
      command at both ends, stale selections, absent or revoked grants, grant-free receipt by the existing parent, and a
      committed move with failed sync. Document how callers retry sync.

## 4. Connect the outline and hosted agent

- [x] 4.1 Add the two configurable outline bindings, default hints and explicit sibling placement in the action picker.
      Test direct execution without a dialog, remapping, first and last boundaries, unavailable neighbors and two
      successive moves of an expanded node. Update the README key table.
- [x] 4.2 Bind both source and destination during agent review and use the returned path and revision for dependent
      steps. Test dismissal, approval, a substituted destination, an external edit and a later step whose old path now
      names another node. Document a reviewed move.

- [x] 4.3 Declare the move arguments once and expose eligible direction-and-sibling pairs in action discovery.

- [x] 4.4 Remove the concrete choice list from action properties. Preview long node paths in one row and unfold them to
      read their full text.

## 5. Verify the integrated change

- [x] 5.1 Exercise the same move through both interfaces. Swap two checkboxes with distinct deadlines and confirm
      selection, deadlines and references after sync. Repeat with positional Rust fields and a restriction on a
      displaced node.
- [x] 5.2 Run `just check-fast` during implementation and after review fixes. Format changed prose with `just fmt-md`,
      validate OpenSpec strictly, and read the edited Backlog records back through the CLI.
- [x] 5.3 At finalization record the maintainer's passing `just check` (or its explicitly delegated run) after the last
      code or input change.

- [x] 5.4 Resolve inspector rows from declarations on the full type and tag chain. Test optional edges, shared
      declarations and the inherited `tag.final` row on actions.

- [x] 5.5 Verify direct type and tag groups and the first contributor of a shared declaration. Compare inline expansions
      at two depths with the same subjects' dedicated inspectors. Check matching values and order and separators at the
      top level only. Test separator navigation, Tab on properties and separators, selection on the separator after
      folding or reopening, and Shift+Tab from mixed and fully folded states. Verify the first group stays visible and
      only fixed children appear under `children`.

- [x] 5.6 Verify the `#node` hierarchy and grants, mixin compatibility, content values and creation bindings across
      core, the format host, the browser and both bundled packages.

- [x] 5.7 Resolve action membership and fixed children through their prototypes. Verify `#tag` supplies `@set-property`,
      `#node` adds creation, movement and deletion, and a structural leaf shows creation with an empty selector. Check
      that execution requires a specific child-type grant and plugin support. Inspect `tag.children` on a tag and a
      concrete node. Check direct property inspection and a user-defined `properties` field after removing the duplicate
      list.

- [x] 5.8 Qualify plugin tags by namespace and local name. Verify a package with a different namespace, the legacy
      fallback, and two plugins contributing distinct tags to one namespace. Inspect the `#markdown.task` prototype on
      the checkbox type and the inherited deadline on checked and unchecked instances. Set an empty property through the
      ordinary editor. Verify the initial save creates an anchored entry or reuses the only eligible entry missing the
      field. Check cancellation, invalid input, stale targets and multiple candidate entries preserve the view file.
      Confirm each checkbox shows its deadline inline even when unset. Edit each of two stored deadlines, reopen the
      project and check the same entries and CEL view key. Disable the plugin and check the type, instances and view
      file.

## Workflow follow-up

- Archive the change and include the updated specs and completed TASK-46 record in the implementation PR.
