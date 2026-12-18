# Tasks

## 1. Define rules and their owners

- [x] 1.1 Record the maintainer's review of the proposed schema 1 fragment before changing the on-disk format. Check the
      agreed project and plugin examples against the design.
- [x] 1.2 Add `#system.rule`, `Rule` and `List<Rule>` in `ardent-core`. Test inherited name and description, required
      formula and message, type defaults and both fixed union formulas. Update `AOM.md` and the owner list in
      `AGENTS.md`.
- [x] 1.3 Resolve rule identities and origins across action and receiver prototypes. Test shared ancestors, same-name
      rules on different owners, duplicate declarations, local removal and a second grant that cannot bypass a check.
- [x] 1.4 Load and save local project rules on definitions and extensions. Round-trip the design example and test
      unknown actions, invalid fields, preserved grants, unchanged legacy files and attempts to override provider rules.
- [x] 1.5 Load format and view manifest declarations in `ardent-format`. Test qualified owners, missing messages,
      unchanged packages and plugin-only rules. Verify the examples in `guests/README.md` against package fixtures.

## 2. Evaluate rules on typed inputs

- [x] 2.1 Bind effective properties for tags and nodes in `ardent-cli`. Verify calculated and inherited values, distinct
      qualified names, ordered children and descendants, guarded absence and failed providers in CEL tests.
- [x] 2.2 Extend the computed guest's input analysis. Restrict action arguments and host time to preconditions. Test
      typed selectors, outstanding arguments, a shared clock reading across midnight and a fresh execution check.
      Document the bindings in `README.md`.
- [x] 2.3 Compile and check both kinds of declaration. Test false, absence, text that looks Boolean, invalid syntax,
      effectful calls and exhausted limits. Assert rule, target, message and cause, and unchanged inputs. Follow
      `guests/README.md` for guest checks and rebuild the embedded evaluator and affected packages.

## 3. Validate complete candidate data

- [x] 3.1 Check completed node and project tag drafts and assignments after required inputs resolve. Test cancellation,
      false invariants and unchanged configuration, source and views on failure.
- [x] 3.2 Check local values, clears, restores and plugin-accepted view fields. Test the first stored edit and a
      rejected date range. Verify a rejected first edit creates no entry.
- [x] 3.3 Check every affected inheritor on provider, formula, rule and hierarchy edits. Test two files, an inheritor
      without a local entry and a change to an optional input. Reject reducing frequency from three to two at count two.
- [x] 3.4 Check a complete action candidate before publication. Test simultaneous count and status changes, a moved
      child's old and new ancestors, rejected workspace edits, stale inputs and no pending write after rejection.
- [x] 3.5 Report external violations during sync. Test cached warnings, a changed view with unchanged source, repair of
      one task while another is invalid, and no warning for a waiting task. Document the repair in `README.md`.

## 4. Enforce action preconditions for every caller

- [x] 4.1 Add a fixture for `@task.markDone` and expose failure reasons during discovery. Test the day before and the
      start date with and without a grant. Verify unknown arguments defer only dependent checks.
- [x] 4.2 Check direct, reviewed, single-file and workspace edits on current inputs. Test a direct request without
      discovery, a disabled choice and a changed clock or stored field after review. Compare terminal and CLI results.
- [x] 4.3 Recheck underlying actions after command interaction. Test a stale prompt and a plugin command proposing an
      invalid result. Verify the original target and existing review controls survive.
- [x] 4.4 Check each hosted step on projected and actual state. Test an invalid intermediate step, a failure before the
      first write and a change between commits. Verify the agent sees the failed rule and completed steps.

## 5. Edit project rules in the Inspector

- [x] 5.1 Show effective rules, origin links and failed preconditions on actions. Test navigating to the declaring owner
      and back, inspecting the base and preserving read-only inherited and plugin rows.
- [x] 5.2 Add local rule drafts and deletion to the existing list editor and declaration writer. Test creation, rename,
      formula, message and description edits, removal, cancellation, stale drafts and persistence after reopening.
- [x] 5.3 Test adding a false precondition to an inherited action and refusing an invariant that breaks a descendant.
      Verify the documented Inspector workflow in `README.md` and that the original grants and operation survive.

## 6. Verify the integrated change

- [x] 6.1 During implementation and review run `just check-fast` after code or input changes, including the last fix.
      Record the result in TASK-64.
- [x] 6.2 Run `just fmt-md` on changed Markdown except snapshot inputs. Review the diff, read TASK-64 back through
      Backlog and pass `openspec validate --all --strict`.
- [x] 6.3 At finalization record the maintainer's passing `just check` after the last fix, or run it if delegated. Keep
      the verification item open until that result exists.

## Workflow follow-up

- Archive the change in the implementation PR, validate the resulting specs and finalize TASK-64.
