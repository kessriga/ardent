# Tasks

## 1. Tag definitions and YAML

- [x] 1.1 Model declaration identity, the built-in hierarchy and typed member values in ardent-core. Test one value for
      a common base, two independent same-name declarations and distinct values on sibling nodes.
- [x] 1.2 Read project tag definitions and anchored tag entries with the existing YAML types. Test round trips, RGB
      validation, repeated tags, invalid bases, cycles, reserved IDs, unknown fields and wrong value types. Document the
      YAML fragments alongside the example.

## 2. Format plugins and sync

- [x] 2.1 Extend the format host with a bounded optional tag interface and scanner-only fallback. Cover file roots,
      revision mismatches and invalid node indices. Check that the existing test scanner still opens and contributes no
      extra inline rows.
- [x] 2.2 Supply Markdown heading levels and boolean checkbox state and Rust type tags, visibility and declared-type.
      Update guest fixtures, snapshots, bundled packages and the Rust property reference in README. Cover setext
      headings, plain items, explicit visibility, fields, generic inputs and returns.
- [x] 2.3 Write typed structure nodes and rebuild older cache versions. Verify paths, fingerprints, anchor recovery and
      scanner-only behavior against the existing sync fixtures. Check that the markdown-task view and checked-count CEL
      examples still receive their expected inputs.

## 3. Stored assignments and outline

- [x] 3.1 Load host-owned tag entries during sync and browser refresh. Test cache loss, moved and orphaned anchors,
      conflicting entries and preservation of existing stored views.
- [x] 3.2 Render separate colored spans for custom tags and declaration-aware labels for properties. Cover selection, an
      untagged node, two different suffix colors, computed labels and the type-only property modal.
- [x] 3.3 Save edits by node and declaration. Test selecting the second priority, changing its value and reopening the
      file. Verify that stale edits, read-only type and tag rows, and a change to the shortest unique label cannot
      redirect a write.
- [x] 3.4 Add the manual two-tag example to the existing notes project and document how to open it. Verify the second
      checkbox displays both suffixes, both priority rows and its original deadline. Check that the first checkbox's
      values stay independent.

## 4. Integration verification

- [x] 4.1 Run the agent gate `just check-fast` after each code or input fix, including the last one. Format changed
      prose with `just fmt-md`, validate OpenSpec with `openspec validate --all --strict` and read TASK-28 back through
      Backlog.

## Workflow follow-up

- Record the maintainer's final `just check` result before checking the task verification item.
- Archive the change and update the Backlog task in the implementation PR.
