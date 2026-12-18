---
id: TASK-64
title: Enforce tag invariants and action preconditions
status: Done
assignee:
  - '@codex'
created_date: '2026-12-17 14:52'
updated_date: '2026-12-18 01:58'
labels: []
dependencies: []
references:
  - TASK-60
  - TASK-61
  - TASK-63
  - AOM.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/computed-node-properties/spec.md
  - openspec/specs/source-actions/spec.md
  - openspec/specs/commands/spec.md
  - openspec/specs/sync/spec.md
  - openspec/specs/outline-browser/spec.md
  - openspec/specs/ardent-schemas/spec.md
  - openspec/specs/hosted-agent/spec.md
  - openspec/specs/stored-view-properties/spec.md
  - openspec/specs/format-components/spec.md
  - openspec/changes/archive/2026-12-18-task-64-tag-invariants
documentation:
  - backlog/docs/doc-3 - Ardent-architecture-migration-plan.md
  - backlog/docs/doc-4 - Ardent-architecture-analysis.md
type: feature
ordinal: 64000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A valid field can leave a task in an invalid state. Lowering its frequency from three to two after two completions would
silently finish it. A tag invariant checks the complete result of an edit. An action precondition checks whether the
action can run now. A task waiting for its next period is valid even while `@task.markDone` is unavailable.

Represent both kinds of check as named rules with pure Boolean Common Expression Language (CEL) formulas and messages.
Let readers inspect all rules and edit local project rules in the Inspector. Apply the same checks to terminal, direct,
command and hosted agent requests.

Use fixtures so this work can land before TASK-60. That task owns the task plugin and its scheduling rules.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Tags can declare invariants and actions can declare preconditions as Boolean CEL formulas with messages.
- [x] #2 Project and plugin rules use the same checks. Evaluating a rule has no side effects.
- [x] #3 `⁘system.tag.invariants` combines rules by union through `base` and `tags`. Descendants retain them.
- [x] #4 Creation, assignment and edits validate the final effective values of every affected entity before saving.
- [x] #5 A change to inherited values fails if it would violate an invariant on a descendant.
- [x] #6 A single action may change several values together if the complete result satisfies all invariants.
- [x] #7 Discovery explains unmet preconditions when inputs are known. Passing a check grants no permission.
- [x] #8 All callers recheck preconditions on current state and arguments before execution, including after review.
- [x] #9 False, absent or invalid results block the write and identify the rule and target. No partial edits remain.
- [x] #10 Sync reports invariant violations from external edits, preserves the data and allows a corrective edit.
- [x] #11 Tests reject lowering `frequency` to 2 on an active task with 2 of 3 repetitions complete.
- [x] #12 Tests block `markDone` before the next period starts and allow it on the start date with a valid grant.
- [x] #13 Rules inherit from `#system.rule`. Each has an owner, a local name, a required formula and a required message.
- [x] #14 `⁘system.action.preconditions` and `⁘system.tag.invariants` use fixed `union(this)` by rule identity.
- [x] #15 A tag can strengthen an inherited action without changing its ID, arguments or call. No grant bypasses a rule.
- [x] #16 Both rules read properties, children and descendants. Guarded optional reads work. Unguarded absence fails.
- [x] #17 Only preconditions receive typed arguments and host time. Execution checks a fresh snapshot after review.
- [x] #18 Readers can create, edit and remove local project rules in the Inspector. Changes survive sync and reopening.
- [x] #19 Inherited and plugin rules are read-only on the receiver. Readers can follow rules to their owners.
- [x] #20 Saving an invariant checks affected entities. A valid precondition can be saved while false.
- [x] #21 The Inspector shows each rule once and keeps same-name rules from different owners distinct.
- [x] #22 Invalid, stale or canceled rule edits leave the existing declarations and data unchanged.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 The final summary records the maintainer's passing manual run of the full suite (just check) after the last fix
      when the AGENTS.md verification gate requires Cargo. For prose or planning changes only, the documentation checks
      passed.
- [x] #2 Changed Markdown is formatted with rumdl
- [x] #3 README and specs match the new behavior
- [x] #4 OpenSpec change archived in the same PR when the task has one
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Define rule entities, ownership and inheritance. Review the proposed project and plugin declaration formats.
2. Bind typed inputs in the existing CEL evaluator and test optional reads, failures and clock changes.
3. Validate complete edits and affected inheritors before publication. Test external violations and repair through sync.
4. Enforce preconditions during discovery, preview and execution for each caller, including after review.
5. Add Inspector navigation and local rule editing. Test persistence, cancellation and ownership.
6. Verify against the OpenSpec scenarios and the project gate.

7. Fix the second review findings in order. Apply inherited preconditions to built-in actions, check rewritten
   references, repeat workspace checks after approval, evaluate fully bound choices, load tag views once per pass and
   share precondition checks. Add regression tests and run the review gate.

8. Check workspace rules once before publication and preserve recovery. Resolve built-in verbs independently of tag
   names. Carry proposed references into later steps and share view decoding. Reject unknown functions and provably
   non-Boolean rules at declaration time. Test each case and rerun the review gate.

9. Fix the fourth review findings in order. Reject unresolved tag assignments, track surviving siblings during moves,
   load format functions and check result types, named arguments and call arity. Show placement failures and reuse the
   validated view changes during staging. Verify with regressions and the review gate.

10. Fix the fifth review findings in order. Protect child rule inputs and moved nodes. Validate standalone and shared
    format rules. Compare format results and reject invalid expression types. Reuse move checks and creation previews.
    Add regressions and run the review gate.

11. Fix review six in order. Resolve conflicting assignments across files, supply typed tag lists, check nested
    expressions, retain unrelated warnings and reuse evaluators during sync. Cover the failures, repeat the 51-file
    measurement and run the review gate.

12. Check moved tag assignments before actions, protect rules during property renames, expose tag metadata to rules,
    validate nested CEL types and share document evaluation between sync checks. Add regressions and repeat the review
    gate.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The maintainer approved the schema 1 fragment in the TASK-64 design for project definitions, extensions and plugin tags.
Keep invariants ordered and key ordered precondition lists by action ID.

Implemented the approved rule lists on project and plugin tags. The Inspector edits each local rule as one JSON object
in the list editor. It shows inherited and plugin rules with owner links. The CLI uses the existing Jiff dependency
directly to read the local date and timestamp from one instant per precondition check.

Rebuilt the embedded CEL evaluator. The native guest suite and all three package tests passed. The fixed-clock tests
cover December 17 and 18, including typed arguments and a missing grant. Command tests change the rules while a prompt
is open and verify that rejection preserves the other writer’s configuration. Hosted plan tests cover rejection before
the first write and after one completed step.

Review fixes cover all nine findings. Moves check the proposed stored properties and required children on both parents.
Hosted steps carry the moved entries forward. Deleting a node preserves unrelated warnings on surviving siblings.
Renumbering a sibling affects a rule only when its inputs change. The evaluator now tracks label reads explicitly.

Tag rules and action arguments use typed ranges. Local property edits use the receiver's declaration. Discovery checks
each sibling placement and destination. Creation checks the child type before asking for initial values. Source edits
share the same validation path, and rules reuse the document's child index and property names.

After the final fixes, `just check-fast` passed with 1,255 Rust tests and the install recipe test. The harness marked 29
tests ignored. All 230 guest tests and three packaging tests passed. Isolated CLI checks confirmed both rejected moves
left the files intact, a deletion preserved the remaining warning, and a label-dependent rule still blocked a new
failure. With 3,200 headings, a debug sync took 4.87 seconds for a child-count rule and 4.96 seconds for a node-kind
rule.

Formatted the changed Markdown and reviewed the diff. All 20 items passed `openspec validate --all --strict`. The
maintainer's full `just check` and the OpenSpec archive remain open for finalization.

The second review found six issues. Built-in actions now inherit the rules on system.action. Renames and moves check
references in configuration and views, including inherited values on nodes outside the edited files. Hosted plans repeat
workspace checks before the first write. Discovery evaluates rules that read the whole argument map once all arguments
are known. Workspace checks reuse the selection’s tag views and the source precondition evaluator.

Isolated CLI checks confirmed that a locked subtree stays intact. Rejected renames and moves preserve source,
configuration and saved views. A valid move updated a third file’s reference and sync reported no warnings.

After the second review fixes, `RUST_TEST_THREADS=1 RAYON_NUM_THREADS=2 just check-fast` passed outside the sandbox. The
run passed 1,259 Rust tests and the install test, with 29 tests ignored. The regression tests cover inheritance,
reference rewrites, discovery and a move that expires between review and approval. The sandbox blocked a temporary file
write, and parallel runs timed out on Rust rename tests. All 47 browser tests passed in the serial run.

The third review found six issues. Workspace actions check preconditions before the first write. A time window that
closes during a move no longer prevents completion or recovery. Publication reuses the candidate check while its inputs
match and still verifies grants, revisions and conflicts. A project tag named delete-node cannot hide the inherited
action rules.

Hosted plans now use the same decoded configuration and views for staging and validation. Later steps see references and
source text proposed by preceding steps. Sync rejects unknown calls and expressions whose result cannot be Boolean. An
isolated two-rename plan failed before approval and left the original heading and configuration intact.

Rebuilt the embedded evaluator and verified its bytes against a second build. All 231 guest tests and three packaging
tests passed. Repackaging produced different Markdown, Rust and YAML binaries. Their source and manifests were
unchanged. Both builds produced identical node lists for sample files in all three formats, so the existing format
packages remain in place.

After the third review fixes, `RUST_TEST_THREADS=3 RAYON_NUM_THREADS=2 just check-fast` passed outside the sandbox with
1,269 Rust tests and the install test. The harness ignored 29 tests. The new tests cover expiry before the first write,
expiry during publication and recovery, a shadowed built-in action, projected references across files and invalid
declarations. All 20 OpenSpec items passed strict validation. The maintainer’s full gate and the archive remain open.

The fourth review found eight issues. Conflicting tag assignments now block edits. Moves preserve existing warnings when
sibling paths change. Sync accepts format functions and Boolean node fields. It rejects non-Boolean selectors,
misspelled arguments even when the rule reads the whole map, and calls with the wrong number of arguments. The inspector
explains each blocked placement. Hosted plans reuse the reference changes computed during validation.

After these fixes, `RUST_TEST_THREADS=3 RAYON_NUM_THREADS=2 just check-fast` passed outside the sandbox with 1,274 Rust
tests and the installation test. The harness ignored 29 tests. All 231 guest tests, three packaging tests and 20 strict
OpenSpec checks passed. Rebuilt the embedded evaluator. The three rebuilt format binaries differed, but sample outlines
matched, so the bundled format packages remain unchanged. The maintainer’s full gate and the archive remain open.

Fixed all eight findings from the fifth review. Conflicting child assignments now block dependent edits. Moves check the
moved node at its new path. Standalone browsing validates plugin rules, and scanners sharing a namespace retain their
own file rules. Existing warnings survive node renumbering when the format results stay the same. Sync rejects known
type errors in rule expressions. Move discovery checks receiver-only conditions once and honours cancellation. Creation
uses one proposed document for required calculations and invariants.

The final `RUST_TEST_THREADS=3 RAYON_NUM_THREADS=2 just check-fast` run outside the sandbox passed 1,278 Rust tests and
the installation test. The harness ignored 29 tests. All 20 strict OpenSpec checks passed. Replayed the reported cases
in temporary projects, including standalone browsing and a staged rename. The full gate remains with the maintainer.

Fixed all five findings from the sixth review. Conflicting assignments across tag files block deletion of the node and
any parent whose rule depends on it. Rules read tag IDs as a list. Sync rejects known type errors in nested lists, maps
and comprehensions and reports invariant warnings for readable files even when another tag file is broken. Reusing
plugins and compiled rules cut sync time for one edit in a 51-file debug project from about 3.1 seconds to 0.56 and 0.63
seconds in the last two runs.

Replayed the reported cases in temporary projects and checked that changing a rule invalidates cached warnings.
`RUST_TEST_THREADS=3 RAYON_NUM_THREADS=2 just check-fast` passed outside the sandbox with 1,281 Rust tests and the
installation test. The harness ignored 29 tests. All 20 strict OpenSpec checks passed. The full gate remains with the
maintainer.

Fixed all five findings from the seventh review. After an external move between files, preview and execution require
sync before a potentially protected node or its parent can be deleted. Property renames stop and name the rule when its
property reads could change. Rules on project tags can read the base, tags and description. Sync rejects the reported
nested type errors and shares one document between required calculations and invariants.

Replayed the deletion cases before and after sync and verified that correcting a calculation clears the cached warning.
In a debug project with 500 headings, sync with both checks took 1.11 and 1.30 seconds, down from about 1.76 seconds.
The final `RUST_TEST_THREADS=3 RAYON_NUM_THREADS=2 just check-fast` run outside the sandbox passed 1,284 Rust tests and
the installation test. The harness ignored 29 tests. All 20 strict OpenSpec checks passed. The full gate remains with
the maintainer.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Ardent checks inherited tag invariants against the complete proposed edit and rechecks action preconditions before
writing. Readers can inspect rule origins and edit local project rules in the Inspector. Sync reports violations
introduced outside Ardent and permits repairs.

On December 18, 2026, the maintainer delegated the final `just check` run. After the last Clippy fixes, formatting,
Clippy, 1,631 workspace tests, the build and 11 recipe tests passed. The harness marked 29 subprocess entry points
ignored. The run used two build jobs, two test threads and two Rayon threads. The fast checks, 231 guest tests and three
packaging tests also passed.

Synced ten specs and archived `task-64-tag-invariants` with all 23 steps complete. All 19 remaining items passed
`openspec validate --all --strict`. DOC-3 and DOC-4 describe the migration work that follows this baseline.
<!-- SECTION:FINAL_SUMMARY:END -->
