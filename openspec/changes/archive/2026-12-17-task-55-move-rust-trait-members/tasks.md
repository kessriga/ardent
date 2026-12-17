# Tasks

## 1. Establish which traits can receive the member

- [x] 1.1 Extend the `ardent-rust-move` worker to resolve a selected trait declaration and match implementations in
  ordinary and test builds. Test aliases, repeated names, equivalent generic parameters, incompatible bounds,
  overlapping coverage, conditional code and local consumers.
- [x] 1.2 Classify explicit definitions, inherited defaults and additional recipients. Test required methods, associated
  types, constants, an extra recipient of a default and a missing match even when the source inherits the default.
- [x] 1.3 Extend Rust guest selection, receipts and `guests/rust/package.json`. Check that only direct declarations can
      start the move and that trait implementation members cannot move independently. Retain the module and inherent
      tests.

## 2. Verify related edits as one move

- [x] 2.1 Add the optional component export and guest and host bindings. Document the contract in `guests/README.md`.
  Test older packages, omitted and duplicate definitions, wrong parents and unrelated same-name members.
- [x] 2.2 Verify each source and destination against the projected workspace in `ardent-cli`. Test denied source,
  receipt and repair grants, excluded files and out-of-scope queries. Confirm each failure leaves all files intact.
- [x] 2.3 Prepare one set of edits for all subtrees. Test several moves in one file and across files, preserving
  attributes, documentation, empty blocks, descendants, parameter bindings and sibling order.
- [x] 2.4 Repair imports and qualified uses. Compare the language server and worker results in both snapshots. Add live
      Rust Move cases for a retained shared import, unrelated names, associated types and constants, a changed method
      target, a source-only bound, an invalid default and an affected trait object. Check applied trait arguments and
      new rust-analyzer errors. Leave compiler verification to the user or agent and say so in review.

## 3. Review, publish and recover

- [x] 3.1 Show the same destination paths and affected implementations in the outline and agent. Test direct requests,
  an earlier projected agent edit and a default recipient with no replacement. Verify cancellation writes nothing.
- [x] 3.2 Bind all implementation pairs and default recipients to the approval. Test a revoked permission and a new
      recipient with unchanged edits before publication and during recovery. Confirm stale approval permits no further
      writes.
- [x] 3.3 Verify the combined node path mapping and transfer views together. Test several donors, interrupted writes,
  conflicting changes, references and backlinks. Check that repeated sync preserves each entry exactly once and that
  later agent steps receive the moved declaration’s node path and revision.
- [x] 3.4 Update `README.md` and `guests/rust/README.md` with tested examples and refusal cases. Rebuild the release
  packages per `guests/README.md`. Check that the packaged Rust guide and declared parents match the guest.

## 4. Verify the integrated change

- [x] 4.1 Run `just check-fast` after code or input changes, including the last review fix. Verify guest tests and
  packaging per `guests/README.md` at finalization.
- [x] 4.2 Run `just fmt-md` on changed Markdown except snapshot inputs, inspect the diff, read TASK-55 through Backlog
  and run `openspec validate --all --strict`.
- [x] 4.3 Record the maintainer’s passing `just check` after the last fix in TASK-55’s final summary before checking the
  verification item. Run the full gate only if delegated.

## Workflow follow-up

- Archive the change in the implementation PR, validate the resulting specs and read back the updated TASK-55.
