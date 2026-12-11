# Tasks

## 1. Share action discovery and preparation

- [x] 1.1 Define the shared ID, typed arguments and node result for create, set and plugin actions. Test that the
      outline and agent discover the same contract and reject invalid arguments.
- [x] 1.2 Adapt create and set to return verified replacements and existing view effects. Run the existing
      positional-create, outstanding-property, grant and single-file cases through their usual entry points.
- [x] 1.3 Add a deterministic test provider for `rust.rename`. Verify its two-file response exposes the renamed
      declaration as the result, and preparing it leaves project files untouched.

## 2. Authorize and bind a workspace edit

- [x] 2.1 Enforce action-specific write scope and validate every replacement against snapshot bytes. Test a caller
      without an outline, an excluded caller, an escaped path, revoked permission and overlapping ranges.
- [x] 2.2 Capture source revisions, resolution inputs and file membership. Test that an existing or newly added file
      gaining a caller invalidates an otherwise identical diff before the first write. Verify a fresh preview includes
      it.
- [x] 2.3 Retain the approved replacements. Use a provider that counts preparation requests to verify approval never
      asks for a second rename. Check unrelated same-name calls keep their bytes.

## 3. Review dependent steps

- [x] 3.1 Stage changes to all affected files and bind results on the projected workspace. Test a set step that
      introduces a caller before rename and a set step targeting the rename result. Reject a provider that cannot read
      projected inputs.
- [x] 3.2 Render old and new text by file and enclosing node in both review paths. Test multiple replacements on one
      line without an outline, cancellation, and whole-plan approval.
- [x] 3.3 Update the README's source-action and agent guidance with the scoped grant, line fallback and stale-preview
      example. Verify the descriptions against the review fixtures.

## 4. Publish and recover

- [x] 4.1 Under the project lock, check approved inputs and permissions before publication and between steps. Test an
      external edit between steps and confirm the outcome preserves the completed step.
- [x] 4.2 Persist pending approved writes using the existing recovery conventions. Inject failure after each file
      boundary and test recovery twice. Verify intervening changes survive and the report distinguishes applied, failed
      and skipped replacements.
- [x] 4.3 Test a sync failure after publication. Verify a sync retry performs no source write and the README explains
      how to distinguish a rejected edit from a committed edit awaiting sync.

## 5. Verify the implementation

- [x] 5.1 Run `just check-fast` after code or input changes through the final review fix. Format changed prose with
      `just fmt-md` and run `openspec validate --all --strict`.
- [ ] 5.2 At finalization, record the maintainer's passing `just check` after the last fix in TASK-39. Read the updated
      task back through Backlog.

- [x] Resolve the five PR review findings and verify grant removal, private receipt permissions, projected reference
      choices, conflict diagnostics and abandonment, and Git exclusion in existing projects.

- [x] Verify recovery after an undo, checked publication on unsupported filesystems, ignore-file staging, independently
      resolved rename ranges, preflight of structural grants, and discovery with a stale tag assignment.

## Workflow follow-up

- Archive the change and update its Backlog reference in the implementation PR.
