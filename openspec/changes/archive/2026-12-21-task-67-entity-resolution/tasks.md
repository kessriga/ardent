# Tasks

## 1. Establish the comparison

- [x] 1.1 Reproduce the TASK-64 fixtures with 500 headings and 51 independent files. Include a required calculation and
      an invariant. Record the baseline revision, inputs, warnings, evaluation counts and timings in TASK-67.
- [x] 1.2 Extend the existing tests in `browse/computed_tests` and `tests/sync/fast.rs` to compare one declaration
  through the Inspector, a rule and sync. Verify a tag with local priority 5 yields 10 and a node overriding it with
  4 yields 8 when the formula doubles the local input.

## 2. Resolve from supplied inputs

- [x] 2.1 Add `ardent-eval` and its tests to `just check-fast`. Document the input and result types. Demonstrate node
      and tag resolution from memory in tests without a terminal document, CLI report or filesystem scan.
- [x] 2.2 Adapt the model's contribution and origin tracking in `ardent-core`. Test omission, clear, restore, named
  child defaults, replacement and list union. Assert the declaring owner, first contributor and value sources.
- [x] 2.3 Move formula evaluation and rule inputs into `ardent-eval`. Test conflicting short names, local declarations,
      tag metadata, ordered children, computed descendants, legacy checkbox comparisons, typed ranges and repeated
      entries.
- [x] 2.4 Separate presence, evaluation errors and requirement checks. Test `null`, empty text, zero, false, empty
      lists, failed providers, cycles and exhausted budgets. Verify that independent results survive and failed reads
      cannot satisfy an absence guard.

## 3. Migrate consumers to full evaluation

- [x] 3.1 Build node and tag Inspector rows from the shared results. Compare headless results with the fixtures in
  section 1 and confirm that regrouping or relabeling rows leaves rule outcomes and edit targets unchanged.
- [x] 3.2 Use one resolved state per file revision for sync requirements and invariants. Count evaluations when both use
      a calculation. Verify that a plain stored scalar still needs no formula execution.
- [x] 3.3 Migrate source, view, tag, declaration and workspace checks, including previews, single-file edits and hosted
      plans. Exercise direct and reviewed calls. Verify separate current and proposed values, fresh clocks and typed
      arguments. On rejection, compare authored bytes and pending recovery records with their originals.
- [x] 3.4 Remove superseded row lookups from evaluation. Check that sync and action validation no longer construct
  terminal documents and that the shared evaluator has no CLI or terminal dependency.

## 4. Reuse diagnostics between processes

- [x] 4.1 Extend the schema 1 verification record with per-file signatures and diagnostics. Test atomic replacement,
  empty results, deletion, malformed and older records, interrupted checks and existing symbolic link protections.
- [x] 4.2 Compare file inputs after view reconciliation. In separate sync processes, change one independent file and
  prove the other 50 run no property calculations or invariants. Verify that unchanged replay runs no evaluations.
- [x] 4.3 Compare incremental output with full evaluation on identical final inputs after source, view, assignment,
  declaration and provider changes, moves, deletions and repairs. Check warning identity, order, duplicates and exit
  status. Cover a cross-file dependency that forces full evaluation and an unreadable view beside a valid file.
- [x] 4.4 Update the README sync guidance. Verify that clearing derived diagnostics reproduces the documented warnings
  and preserves source, configuration and authored view bytes on a stable project.

## 5. Verify the complete change

- [x] 5.1 Repeat both fixtures with the same build settings, machine and inputs. Record cold, unchanged and edited
  timings separately from counts of formula evaluations, component starts and scans. Explain differences from the
  baseline and compare full and incremental results.
- [x] 5.2 Run `just check-fast` after code or input changes, including the last review fix. Confirm the new crate's
  tests ran. Format changed Markdown with `just fmt-md`, read TASK-67 through Backlog and run
  `openspec validate --all --strict`.
- [x] 5.3 At finalization, record the maintainer's passing `just check` result after the last fix, or run it if
  delegated. Keep the verification item open until the final changes pass.

## Workflow follow-up

- Archive the change in the implementation PR, update the task reference and validate the resulting specs.
- Check the acceptance criteria and complete TASK-67 through Backlog using the recorded evidence.
