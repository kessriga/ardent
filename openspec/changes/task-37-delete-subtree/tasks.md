# Tasks

## 1. Grant and discover deletion

- [x] 1.1 Declare zero-argument subtree deletion on `#root` in ardent-core. Test inheritance, declaration provenance,
      the primary edit key, and direct versus enclosing-node restrictions.
- [x] 1.2 Round-trip `delete-node` in the existing anchored restriction list. Test reopening an older entry and toggling
      delete without disturbing other restrictions.
- [x] 1.3 Add and document the optional deletion extent interface in the format WIT, ardent-format and
      `guests/README.md`. Cover an older scanner and invalid boundary reports in host tests.

## 2. Support both bundled format plugins

- [x] 2.1 Implement Rust deletion for atomically removable nodes. Cover an annotated function, impl with two methods,
      struct, inline module, and a field with a separator. Compare surrounding bytes, including ordinary comments and
      CRLF.
- [x] 2.2 Implement Markdown deletion for atomically removable nodes. Cover ATX and setext sections, a nested heading, a
      thematic break, end of file and individual list items. Verify parent and peer preservation and reject removal of
      an only item that also erases its list.
- [x] 2.3 Rebuild and stage the bundled packages as described in `guests/README.md`. Verify the packaged Rust and
      Markdown components expose the expected deletion support.

## 3. Verify and publish the edit

- [x] 3.1 Add revision-bound discovery and execution to the shared CLI action host and `action list/run`. Test
      noninteractive invocation, zero arguments, direct submission, stale revisions, changed ownership, file roots and
      disabled or unsupported targets.
- [x] 3.2 Construct the candidate from the reviewed bytes and verify the removal with a rescan. Cover a broken parse,
      missing or reparented survivors, unrelated comment loss, empty files, and repeated labels whose surviving paths
      change.
- [x] 3.3 Publish through the checked single-file replacement and sync path. Test the returned parent for top-level and
      nested targets, preservation of a concurrent edit and sync-only retry after a committed deletion.

## 4. Connect the outline and hosted agent

- [x] 4.1 Show subtree scope in the picker and tag inspector. Test confirmation, cancellation, a stale confirmation and
      selection of the surviving parent after sync. Document the reader interaction in the README.
- [x] 4.2 Extend hosted discovery, plan schema, review and execution. Test an approved empty argument list, extra
      arguments, the parent as a step result, and rejection of deleted or reassigned paths. Document plan approval and
      results in the README.

- [x] 4.3 Bind `outline.delete` to `d`. Check eligibility and open the same confirmation as the action picker. Cover
      remapping, cancellation and an unavailable target.

- [x] 4.4 Use `create-node`, `delete-node` and `set-contents` in discovery, execution and the outline. Check existing
      instance restrictions and plugin compatibility.

- [x] 4.5 Expose Rust attributes and doc comments as children and verify deletion of the annotation and its owner.
- [x] 4.6 Preserve quoted list peer bytes and support removal of the only written Rust where predicate.
- [x] 4.7 Select the surviving parent after a hosted deletion and start a fresh confirmation after a completed log.

- [x] 4.8 Preserve paragraph separators after a final list item and comments before a sole where predicate. Hide the
      newly empty parent as soon as selection moves.

## 5. Verify the integrated change

- [ ] 5.1 During implementation and review, run `just check-fast` after code or input changes. At finalization verify
      both guest and packaging workflows from `guests/README.md` and record the maintainer's passing `just check` after
      the last fix.
- [x] 5.2 Format changed documentation with `just fmt-md`, excluding Markdown snapshot inputs. Run
      `openspec validate --all --strict` and read TASK-37 back through Backlog.

## Workflow follow-up

- Archive the completed OpenSpec change in the implementation PR and record the verified outcome in TASK-37.
