# Implementation tasks

TASK-39 is the implementation dependency. Use its stable action IDs, typed arguments, snapshot, review and recovery
contracts when they land. Run `just check-fast` after code or input changes during implementation and review.

## 1. Package declarations and user settings

- [x] 1.1 Load shared LSP declarations through the tag system. Declare `rust.rename` with its inherited contract and
  grant. Test offline resolution of the stable ID, argument, declaring owner and local restrictions.
- [x] 1.2 Add optional language-server metadata to the verified Rust package and expose the method identifier span from
      the guest. Test a method preceded by attributes and a comment containing its name. Verify older packages still
      scan. Follow `guests/README.md` for guest checks and rebuilding affected release packages.
- [x] 1.3 Enable Rust LSP by default and add User Settings for disabling it or changing its executable. Test missing
      settings, explicit opt-out, an executable override and a conflicting project config or project-pinned package.
      Verify the project cannot launch its chosen executable. Document the working User Settings example and the package
      default in the README.

## 2. Host negotiation and read-only discovery

- [x] 2.1 Open and close a project-scoped session in the CLI. Use a controllable test server to verify initialization,
      document synchronization, negotiated capabilities, startup failure and disconnect. Verify structural actions still
      work.
- [x] 2.2 Request refactorings for the current range when supported. Test distinct ranges, empty and disabled offers,
  and a command-only reply. Verify discovery performs no edit and executes no command.
- [x] 2.3 Map Rust identifier bytes to negotiated document positions and rename responses to TASK-39 snapshot edits.
      Test a non-ASCII prefix, versioned and unversioned documents, an unsupported operation and a stale or invalid
      range.

## 3. Shared preview and apply

- [x] 3.1 Connect the outline and agent to the same rename preparation. Test identical typed requests and previews,
  direct calls without grants, canceled approval and a title matching an unrelated command.
- [x] 3.2 Exercise the rename grant with a two-file Rust fixture and a compatible `rust-analyzer`. Verify declaration
      and resolved caller changes, preservation of a same-spelled method’s call, and sync after approval. Document how
      to reproduce this test and distinguish it from the deterministic protocol tests.
- [x] 3.3 Test policy and revision rejection before any write, including a denied path and an externally edited caller.
      Verify rejection names the affected file and preserves both files. Use TASK-39’s recovery tests for interrupted
      writes.

## 4. Browser controls and documentation

- [x] 4.1 Add the configurable `C` binding and read-only Commands outline. Test entry from both panes, plugin grouping,
  inherited owners in the inspector, offline reasons, inert selection and Esc restoring the original selection.
- [x] 4.2 Bind `r` in the source outline to rename and expose contextual discovery in the action picker. Test the
      new-name prompt, cancel, approval and unavailable target. Verify `r` still replaces a character in the text
      editor.
- [x] 4.3 Document `C`, `p`, `r` and the distinction between structural name edits and semantic rename. Walk the README
      example from a selected method through preview and compare its replacements with the two-file fixture.
- [x] 4.4 Open the rename prompt immediately and grant rename to named Rust declarations. Verify the bundled examples
      with a live server and check record shorthand edits through review and publication.
- [x] 4.5 Verify LSP file and directory moves, destination and content checks, shared preview, publication and recovery
      after an interrupted module rename.
- [x] 4.6 Start enabled servers in the interactive project browser when it loads verified plugins. Exercise startup,
      opt-out, shutdown, sharing with the first preview, and ordinary one-shot commands.
- [x] 4.7 Make each file, target and replacement field navigable in the shared review. Verify independent folds,
  repeated edits under one target and paging through a long field.
- [x] 4.8 Measure rename preparation on the bundled gauge module in its enclosing workspace. Skip cache priming for
  fresh reference checks and verify that edits in sibling crates still invalidate the preview.
- [x] 4.9 Verify parameter binding preservation, local macro captures, raw identifiers and YAML-like names. Check the
  first preview after an ignored caller changes and recovery after an interrupted module move.

## 5. Final verification

- [x] 5.1 Format changed Markdown with `just fmt-md`, read TASK-41 through Backlog and pass
  `openspec validate --all --strict`. Review the diff against the capability deltas.
- [x] 5.2 At implementation finalization, record the maintainer’s passing `just check` after the last code fix, or run
  it if delegated. Record the two-file server test outcome separately in TASK-41.

## Workflow follow-up

- Archive the change in the implementation PR and update TASK-41 with the verification results.
