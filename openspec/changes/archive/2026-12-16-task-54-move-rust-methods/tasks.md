# Tasks

## 1. Check compatible implementations

- [x] 1.1 Extend selection and analysis in `ardent-rust-move` for direct inherent functions. Test receiver and
  receiverless selections and retain rejection tests for nested functions and trait members.
- [x] 1.2 Resolve both blocks and compare applied types and bounds in ordinary and test builds. Test same-spelling types
      from different modules, specialization, stronger and weaker bounds without callers, and equivalent inline and
      `where` bounds.
- [x] 1.3 Return the unique enclosing parameter mapping and resolved uses as worker evidence. Test renamed type,
  lifetime and const parameters, repeated uses, ambiguous mappings, capture and conflicting build results.
- [x] 1.4 Batch destination checks over the private worker connection in `ardent-cli`. Verify cancellation, missing
  evidence and stale responses cannot yield an eligible destination.

## 2. Extend the Rust format plugin

- [x] 2.1 Update Rust Move parent types, receipts, selection and insertion. Test same-module moves in both directions,
  annotations, repeated labels and empty blocks. Reject original parents, mixed module and member moves, trait
  blocks, associated constants, name conflicts and other crates.
- [x] 2.2 Separate inherent caller handling from module path repairs. Test that qualified and method calls stay intact,
      public methods produce no spurious warning and dependencies still receive required access checks.
- [x] 2.3 Add and document the optional substitution export in WIT and `guests/README.md`. Bind it in the guest and host
      and implement it for Rust. Test a renamed parameter in a signature, bounds and body, plus an older component
      without the export.
- [x] 2.4 Rebuild the Rust release package following `guests/README.md`. Update package assertions and verify the
  installed package exposes the intended parent types, receipt and single destination argument.

## 3. Verify and review the move

- [x] 3.1 Apply the shared candidate checks in outline discovery, agent discovery and direct requests. Test identical
  destination lists, disabled grants, ambiguous ownership, offline behavior and an earlier staged agent edit.
- [x] 3.2 Validate proposed substitutions against worker evidence and translate changed ranges and projected
  definitions. Test different name lengths, simultaneous substitutions and unchanged unrelated bindings. Reject
  extra, overlapping, forged and missing edits without weakening path checks.
- [x] 3.3 Verify the projected owner, `Self`, fields and call targets in both snapshots. Test dot calls, qualified
  calls, constructors, recursion, unrelated methods, denied field access and a switch to an inherent method.
- [x] 3.4 Bind the evidence to review and recheck it before publication and recovery. Exercise a cross-file move in the
      outline and agent. Check the same preview, no writes on cancellation or stale approval, retained empty block and
      view entry, and the resulting node path after sync.
- [x] 3.5 Update `README.md` and `plugins/rust/README.md`. Check the examples against the tested destination paths and
      document when Rust Move refuses a request.

## 4. Verify the integrated change

- [x] 4.1 Run `just check-fast` after code or input changes, including the last review fix. Verify the guest and package
      checks from `guests/README.md` at finalization.
- [x] 4.2 Format changed Markdown with `just fmt-md`, inspect the diff, read TASK-54 through Backlog and run
  `openspec validate --all --strict`. Leave snapshot inputs untouched.
- [x] 4.3 After the last fix, record the maintainer’s passing `just check` result in TASK-54’s final summary before
      checking the verification item. Run the full gate only if delegated.

## Workflow follow-up

- Archive the change in the implementation PR and validate the resulting specs. Update and read back TASK-54 in the same
  PR.
