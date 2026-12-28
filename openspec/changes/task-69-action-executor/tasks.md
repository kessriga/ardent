# Tasks

## 1. Prepare the complete heading rename

- [x] 1.1 Add a Markdown fixture to the CLI fast tests with a stored priority, tag assignment, incoming view reference
  and project declaration reference. Run the same request directly and with approval. Compare the receiver, node
  paths, effects and authored bytes. Verify that preview and cancellation leave the project unchanged.
- [x] 1.2 Prepare the source edit, assignments, views and configuration together in `ardent-cli`. Share the relocation
  logic used by `Rewritten::reorder` and `views::reorder::stage`. Test descendants, repeated headings, disabled
  actions, fixed strings and unchanged formula text against the proposed state.
- [x] 1.3 Record source, provider, catalog, tag, view, declaration, original owner and position revisions at lookup.
  Extend the creation tests for missing views, stale structures, skipped rule branches and earlier projected inputs.
  Assert the proposal carries the actual reads and detects an owner that disappears before publication.

## 2. Share the decision and review

- [x] 2.1 Extract the common decision into `ardent-actions`, add the workspace dependency and include its tests in
      `just check-fast`. Document preview, rejection and validated publication. Use compile-fail tests to verify that a
      caller cannot publish a draft or preview, construct a validated change or consume one twice.
- [x] 2.2 Resolve current owners and the proposed result with `ardent-eval`. Use a test command to exercise the heading
      edit. Give the target, a declaration owner and a reference owner an error in turn. Verify each blocks the command
      with the correct entity and cause. Permit valid reads from invalid entities and ignore untouched neighbors.
- [x] 2.3 Preserve direct property editing through both execution paths. Test a repair through another property, a
      partial repair, a failed explicit precondition and a successful edit that introduces a new diagnostic. Document
      the distinction between commands and direct edits in the README.
- [x] 2.4 Bind approval to the invocation, typed request, complete effects, owners and original replacement revisions.
  Display the same summary and diff in the CLI, terminal editor and hosted review. Compare all three, reject stale
  digests and verify another session can sync during review. Update the README review example.

## 3. Publish once and recover safely

- [x] 3.1 Stage the proposal's replacements. In the existing callback under both locks, recheck permissions, support,
  restrictions, typed arguments, structure, command eligibility, clock and observed inputs. Pass the validated
  change to storage by value. Test that a mismatched staged replacement cannot publish.
- [x] 3.2 Use the TASK-68 preparation hooks and test clock to vary each input individually through direct and reviewed
  execution. Include new unnumbered references, absent views, swapped positions, provider and policy changes, a
  closing window and stored values that pass or fail. Verify an unrelated change in a replacement file conflicts
  while one outside the affected inputs succeeds. Include these cases in the fast gate.
- [x] 3.3 On every rejection compare authored files with their state just before the attempt to publish, including
  external edits. Check for pending records and run sync twice. Interrupt a successful rename after source exchange
  and verify recovery completes once after expiry, preserves conflicts and reads existing schema 1 receipts.
- [x] 3.4 Compare the checked state with a fresh sync after clearing derived caches. Verify node paths, view entry IDs,
      assignments, restrictions, values, references, backlinks and diagnostics. Check that a committed edit with a
      refresh error can retry sync without another rename. Document recovery in the README.
- [x] 3.5 Save the complete heading publication before source exchange. Recover the exact reviewed replacements after
  each write, including recovered declarations, generated entry IDs, ordering and moves. Preserve conflicting edits
  and support earlier receipts.
- [x] 3.6 Protect the complete heading plan and preserve metadata on whole-view moves. Discard abandoned renames, flush
      replayed removals, name failed files and reuse the checked YAML. Test each recovery boundary.
- [x] 3.7 Bound the open files for whole-view moves and check metadata before removing the original. Test replay through
      a failed directory flush and make the receipt truncation test independent of path separators.
- [x] 3.8 Record each view removal before capture. Recover the original before replay, protect late saves, and test
      interruptions, conflicting paths and cleanup.
- [x] 3.9 Have shared removal check every destination before deleting the named original. Recover cancelled captures and
      test concurrent saves, missing destinations, verification failures and retries.
- [x] 3.10 Pass destination revisions to removal. Recheck each file after reading all destinations. Keep edited copies
      under their original ID until the reader resolves the conflict. Test both save methods and repeated recovery.
- [x] 3.11 Recheck the observations for source replacement, deletion and receipt cleanup. Test a fallback rename,
      recovery without a write, changes to absent views and ambiguous conflicts in both receipt orders.

## 4. Verify the integrated change

- [x] 4.1 Time `just check-fast` after code or input changes and the last review fix. Verify the new crate and both
      callers ran. Keep the gate under ten minutes following AGENTS.md. Format changed Markdown with `just fmt-md`, read
      TASK-69 through Backlog and run `openspec validate --all --strict`.
- [ ] 4.2 At finalization record the maintainer's passing `just check` after the last fix, or run it if delegated. Leave
      the verification item open until that result is available.

## Workflow follow-up

- Archive the change in the implementation PR, update the Backlog reference and validate the resulting specs.
- Check the acceptance criteria and complete TASK-69 through Backlog using the recorded evidence.
