# Tasks

## 1. Host the signed-in, read-only session

- [x] 1.1 Connect the CLI to the local Codex App Server and use its managed ChatGPT login. Exercise account reuse,
      browser sign-in, cancellation and unavailable runtime. Document the required runtime and how to start a session.
- [x] 1.2 Bind source listing and full-file reads to the open project. With commands disabled, verify that planning can
      find a caller in another directory and read its complete source without a format plugin or successful scan. Check
      that moving the cursor preserves the selected edit target and revision, and that reads respect project boundaries.
- [x] 1.3 Disable independent tools and command execution, including capabilities inherited from local settings. Verify
      with a real supported runtime that Ardent-mediated reads work and direct writes to source, Git metadata, tags,
      configuration and plugins are unavailable through alternate paths, open handles or subprocesses. Exercise the
      unsupported-runtime diagnostic.

## 2. Share grants, signatures and checked edits

- [x] 2.1 Extend core action types, optional component exports and format host discovery. Test ordered names, types,
      required flags and constraints, property-specific grants, and compatibility with scanner-only and create-only
      packages.
- [x] 2.2 Route set requests through the project host. Reuse its lock, revision, owner and publication checks. Test a
      valid bounded replacement and rejection of an ungranted, stale, unsupported or out-of-range request with
      byte-identical source.
- [x] 2.3 Implement and package the default Rust grants. Test adding and replacing visibility and return types,
      including an omitted return, a written where clause, surrounding comments and an empty body. Follow the guest
      packaging guide and update the Rust plugin guide.
- [x] 2.4 Expose the same discovery and set requests to the outline and agent. Test setting missing visibility and a
      hidden return child from the function. Verify existing CLI and outline create behavior and document the new
      actions.

## 3. Approve and execute a plan

- [x] 3.1 Render an ordered plan from the structured request, with targets, arguments, prior-step references and a
      Yes/No question at the bottom. Test that No, Esc and closing the session leave source untouched; only an explicit
      Yes starts execution.
- [x] 3.2 Execute the approved steps once, in order, through the project host. Test attempts to substitute a target or
      argument, reorder, append or replay a step. Require a newly accepted plan for changed work.
- [x] 3.3 Carry committed paths and revisions forward. Test an external edit between steps, a revoked grant and a sync
      failure after commit. Verify partial progress and refresh-only recovery in the UI.
- [x] 3.4 Document the two-step example in the README and run it from both the outline and a real signed-in hosted
      session with local commands disabled. Observe the source, return path and empty body after approval, and unchanged
      bytes after declining.

## 4. Verify the integrated change

- [x] 4.1 After each code or input fix run only `just check-fast`, including after the last fix. Format changed
      documentation with `just fmt-md` and run `openspec validate --all --strict`. Review the resulting diff.
- [x] 4.2 Read TASK-36 back through Backlog. Leave the full-suite Definition of Done item open until the maintainer
      confirms a passing manual `just check` after the final fix. Record the result in the task summary.

## Workflow follow-up

- Archive the change in the implementation PR after verification and review.
