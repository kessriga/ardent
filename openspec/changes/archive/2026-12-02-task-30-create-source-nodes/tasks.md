# Tasks

## 1. Declare and resolve create permissions

- [x] 1.1 Extend core tag declarations and project config with create grants keyed by child type. Cover an existing
  config, a valid grant, an invalid invocation in config and duplicate grants through inheritance. Document the YAML
  form beside the README tag examples.
- [x] 1.2 Add optional source creation exports and host validation. Test a scanner without the exports, discovery with
      ordered named arguments, a rejected plugin call and a malformed insertion. Document the exports in the guest
      guide.

## 2. Classify Rust impls and prepare the insertion

- [x] 2.1 Refine impl type tags during the guest tag pass. Verify inherent, generic and trait impls retain their
  structural paths, share the base type, and expose creation only on eligible parents. Document the change to exact
  type matches.
- [x] 2.2 Implement creation of an empty named function in the Rust guest and rebuild the release package following the
      guest guide. Cover empty and populated blocks, comments, line endings, raw identifiers, invalid input, local
      collisions and wrong arity. Verify a scan of the result places the named function directly under the selected
      impl.

## 3. Execute complete requests through the host

- [x] 3.1 Implement common discovery and execution in the CLI crate. Test denied requests, a grant on an unsupported
  parent, a stale source revision, a failed scan and a bad plugin insertion. Check the original bytes in each case.
- [x] 3.2 Implement the guarded single-file write and sync. Exercise competing Ardent writes, a changed path, links and
  write failures. Check permission bits, untouched bytes and the new child under the selected parent. Distinguish a
  committed edit followed by a sync error from a failure before the write.
- [x] 3.3 Add the noninteractive discovery and invocation commands. Document and exercise the two command lines from the
      design with stdin closed. Verify the advertised arguments, success, and a nonzero exit on a missing name.

## 4. Submit from the outline

- [x] 4.1 Add a configurable Create child binding and an inline draft under the selected parent. Test zero, one and
      several permitted types and a type with no required arguments using discovery fixtures. Exercise name entry,
      cancellation, correction after rejection and selection after sync through the browser input handler. Document the
      binding and the inline Rust example in the README.
- [x] 4.2 Cover the same named insertion through both entry points. Verify that only the requested inherent impl gains
  the child and that direct invocation on the adjacent trait impl preserves the file.

## Verification and workflow follow-up

- Agents run `just check-fast` after each code or input fix, including the last. Format changed prose with
  `just fmt-md`, read the task back through Backlog and validate with `openspec validate --all --strict`.
- After implementation, archive this change in the implementation PR. Leave the full-suite Definition of Done item open
  until the maintainer confirms `just check` passed after the final fix.
