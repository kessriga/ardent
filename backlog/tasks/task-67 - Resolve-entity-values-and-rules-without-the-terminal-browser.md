---
id: TASK-67
title: Resolve entity values and rules without the terminal browser
status: Done
assignee:
  - '@codex'
created_date: '2026-12-18 01:14'
updated_date: '2026-12-21 02:26'
labels: []
dependencies:
  - TASK-40
  - TASK-64
references:
  - AOM.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/computed-node-properties/spec.md
  - openspec/specs/outline-browser/spec.md
  - openspec/specs/sync/spec.md
  - openspec/changes/archive/2026-12-21-task-67-entity-resolution
  - crates/ardent-eval/README.md
documentation:
  - backlog/docs/doc-3 - Ardent-architecture-migration-plan.md
  - backlog/docs/doc-4 - Ardent-architecture-analysis.md
type: task
ordinal: 67000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Sync and action checks build terminal documents to read effective values. Give the Inspector, sync and headless callers
the same typed values, origins and diagnostics for nodes and tags. Keep inheritance in the model from TASK-40.

Use full evaluation as the reference. Persist per-file diagnostics under `.ardent/cache/` so a later sync can skip
checks on unaffected files. Keep schema 1 and preserve authored data.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Headless evaluation resolves nodes and tags without a terminal document, CLI report or filesystem scan.
- [x] #2 A shared crate supplies the Inspector, sync and rules with the same typed values, origins and errors.
- [x] #3 Tests cover scoped names, tag metadata, overrides, ordered children and computed descendants.
- [x] #4 Omission and explicit clears differ. Failed providers and absent values produce distinct results.
- [x] #5 Empty text, zero, false and empty lists remain present. Display changes leave rule results unchanged.
- [x] #6 Requirements and invariants reuse one resolved state per file and revision in a sync pass.
- [x] #7 Compare full and incremental results, evaluation counts and timings on the TASK-64 fixtures.
- [x] #8 The fast review gate runs the new crate's tests.
- [x] #9 After one edit in the 51-file fixture, a new sync skips checks on the 50 unaffected files.
- [x] #10 Incremental sync matches full diagnostics after source, view, tag, declaration and provider changes.
- [x] #11 Missing or invalid records and uncertain dependencies trigger fresh evaluation. Actions recheck rules.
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
1. Record the TASK-64 fixture baselines and trace how each writer checks current and proposed values.
2. Build full in-memory resolution in `ardent-eval` using `ardent-core` and the TASK-40 model. Compare node and tag
   results with the Inspector.
3. Move requirements, invariants and action checks to the shared results. Preserve legacy formula inputs and fresh
   precondition checks.
4. Persist per-file sync diagnostics after views settle. Use full evaluation when sync cannot verify the inputs.
5. Compare full and incremental warnings, counts and times, add the new tests to `just check-fast` and follow the
   project verification gate.

6. Apply the eight review fixes in order. Cover short-name ambiguity, revision reuse, cache damage, stored clears,
   calculation origins and invalid typed inputs. Count evaluations during sync, remove the old display-row input path
   and rerun the fast gate.

7. Fix the second review findings in order. Check view failures, named child inputs, tag aliases, tag choices, stale
   indices and browse reuse. Share catalog evaluation and parse formula results once. Repeat the fast gate and compare
   fresh sync processes.

8. Fix the third review findings in order. Preserve omitted tags, reject ambiguous or invalid template inputs and
   respect declared names. Reuse receiver requirements, compile new formulas individually and share proposed tag results
   during restore. Check the CLI examples and repeat the fast gate.

9. Apply the fourth review fixes in order. Defer property errors until use, wait for calculated membership, preserve
   whole floats, separate inherited visibility from local input and retain template errors. Reuse resolved requirements
   and group tag formulas by owner. Test the guest and host and repeat the sync comparisons.

10. Apply review five in order. Preserve numbers with fixed choices, unify deadline presence, respect declared text,
    handle conditional cycles and defer map iteration. Trace required tags and commands, then speed up unrestricted Tag
    checks. Cover all seven with tests and compare CLI and sync results.

11. Apply review six in order. Isolate post-limit recovery, preserve dynamic text, share tag metadata, release formulas
    waiting on cycles, omit failed keys from iteration and report missing requirements on readable files. Test each fix
    and compare incremental sync with a fresh run.

12. Reserve the 25 live Rust language server tests for the full gate. Time the revised fast gate and compare its test
    list with the previous run.

13. Fix review seven in order. Isolate invalid tag entries, expose structural lists on nodes, retain provider errors,
    trace metadata sources, send only referenced formula inputs and omit unused tag aliases. Test all six cases and
    compare cached and fresh sync.

14. Put typed inheritance, local inputs, and requirement decisions in one resolver. Use it for nodes, tags, creation,
    sync and display. Share name selection and input encoding between formula consumers. Validate at the file boundary
    so a bad receiver stops writes to its view and leaves unrelated diagnostics available. Compare the same declarations
    through each caller and recheck cache equivalence.

15. Keep formula errors local to the affected views. Resolve required values on the proposed tag and round-trip its
    metadata. Use typed labels before display text. Compare the same visible property values in formulas. Reuse
    validation within a revision. Verify each boundary with regression tests, then run the guest checks and fast gate.

16. Compare property maps only when equality needs their contents. Keep accepted draft answers separate from missing
    inputs and route tag declarations through their own writers. Check child defaults against the same types and choices
    as local inputs. Test the reported cases, rebuild the guest and rerun the fast gate.

17. Preserve supplied replacements and limit provider errors to the properties they affect. Let tag previews request
    missing writable inputs and count each tag once in list origins. Add regression tests and rerun the fast gate.

18. Move draft input decisions and dependency ordering into ardent-eval. Distinguish an empty result from a missing
    input on the executed branch. Reject unavailable scalar unions and skip unused list unions. Verify node and tag
    drafts, strict saves and cache replay, then rerun the guest checks and fast gate.

19. Let the formula runtime distinguish an empty result that depends on a writable input from one fixed by the draft.
    Test whole-property comparisons, masked conditions and discarded values. Then report independent required
    calculation failures before asking for answers. Rebuild the guest, exercise preview and sync, and run the fast gate.

20. Isolate draft input analysis from ordinary formula results and budgets. Handle map keys and non-null answers
    consistently. Defer creation checks only for prerequisites read at runtime. Round-trip YAML strings that resemble
    booleans. Rebuild the guest and verify each case and the fast gate.

21. Reuse an isolated interpreter for each draft formula. Preserve typed outcomes and property reads, validate known
    results, and check both Boolean answers and small fixed choice sets. Cover field order and impossible answers,
    rebuild the guest, rerun preview and sync checks, and run the fast gate.

22. Check computed references against current targets across evaluation, draft probes and cache reuse. Use eligible
    draft answers for those probes, then cover the 15, 16 and 17 choice cases and verify the CLI and fast gate.

23. Give the evaluator one test for reference dependencies and the host one project snapshot per revision. Check the
    full candidate before single-file and workspace writes, cover both formula syntaxes, then defer empty-choice errors
    until a draft needs an answer. Verify with regression cases, CLI replays and the fast gate.

24. Route source, workspace and Inspector changes through one proposed revision validator. Test tag removal across files
    and required calculations on edited nodes. Reject tag questions without eligible answers. Reuse compiled programs
    per revision, then repeat the Inspector and 51-file checks and run the fast gate.

25. Check required calculations and invariants together on project tags, including changes to their reference targets.
    Resolve blocked tag questions before returning fields. Reuse evaluation sessions for draft inputs and check directly
    affected values in the final proposal. Repeat the three reproductions, time 51-file saves and run the fast gate.

26. Collect reference targets from tag assignments only. Have shared validation check saved and calculated values on
    declaration changes, compose each revision from its own definitions and views, and compare tag deletion failures in
    one pass. Cover mixed views, bounds, reference restrictions, and removed children.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The Inspector, sync and action checks use typed node and tag values from `ardent-eval`. Restore checks match the node,
entry ID and declaration even after the local field is removed. Assigned tag IDs stay typed when the Inspector changes
their display text.

### TASK-64 fixtures before review

I ran the debug binaries from `just check-fast` in sequence on the same Mac with `RAYON_NUM_THREADS=2`, the bundled
Markdown plugin and separate user caches. Each heading requires `review.score` with integer formula `1`. An invariant
checks `node.properties.score >= 2` and warns “Too low”. Each sync ran in a fresh process. Replay changed nothing. Edit
appended ` edited` to the first heading. Full removed only `.ardent/cache/verified/views/project.yaml` after that edit.

Each timing is a single run in seconds. The last column gives formula call counts in the same order, measured separately
with LLDB at `Formula::evaluate_with_functions`.

| Input | Build | Cold | Replay | Edit | Full | Calls |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| 500 headings in one file | 18fda0c2 | 5.737 | 0.045 | 1.138 | 1.099 | 1504 / 0 / 1504 / 1504 |
| 500 headings in one file | TASK-67 | 6.976 | 0.041 | 0.973 | 0.947 | 1504 / 0 / 1504 / 1504 |
| 51 files, one heading each | 18fda0c2 | 5.635 | 0.028 | 0.524 | 0.508 | 257 / 0 / 257 / 257 |
| 51 files, one heading each | TASK-67 | 5.606 | 0.030 | 0.345 | 0.477 | 257 / 0 / 7 / 257 |

Both builds produced identical output in all eight comparisons and exited 0 with 500 or 51 warnings. Edited diagnostics
matched full diagnostics byte for byte. Both builds started the formula engine 9 / 0 / 9 / 9 times and the scanner 1 / 0
/ 1 / 1 times, measured at `CelEngine::instantiate` and scanner `Instance::new`. Cold sync scanned 1 or 51 files.
Replay, edit and full scanned 0 / 1 / 0. A required stored integer of zero needed no formula calls or formula engine
starts.

The 51-file edit skipped 50 unchanged files and saved 250 evaluations. Changing the only file still checks every
heading. Cold sync of that file took longer in this run. These timings vary with machine load. Keeping both project
warnings and file results grew the record from 39,493 to 81,018 bytes for 500 headings and from 4,030 to 14,346 bytes
for 51 files.

### Cross-file check

A `test-view` entry on README.md read a heading from labels.md. Changing the heading from Wrong to Fixed to Changed
produced 1, 0 and 1 warnings. Each full check matched the exit status, diagnostic bytes and stored view bytes. The
record had no per-file entries because the plugin can read other outlines.

### Review and verification

Short names now resolve through their declaring scope or a unique declaration on the receiver. Reusing an evaluator
discards the previous child index and scopes. A checksum covers the project signature, warnings and per-file results.
The Inspector preserves explicit clears in stored views. Calculated values identify their formula or provider, and
invalid typed inputs fail only the affected reads. Formulas and predicates now use the same typed file without a second
set of display rows.

The 51-file test counted 51 file evaluations on the first sync, zero on replay, one after editing a heading and 51 after
deleting the record. In fresh processes, the 51-file and 500-heading fixtures both reproduced the same warnings, exit
status and cache bytes after a full rebuild and after a cached warning changed. Truncating the record or removing a
per-file warning also forced sync to recover the warning.

After all eight fixes, `just check-fast` passed 1,353 Rust tests, including all 17 evaluator tests and 104 sync tests,
plus the install recipe test. The Rust harness ignored 29 tests. Strict OpenSpec validation passed all 21 checks. The
maintainer will run `just check` before finalization.

### Second review

Short and qualified reads of a missing deadline pass the absence guard. Both report the provider error when the view is
unreadable. Replacement and list union include named child defaults. Resetting an optional Tag or Reference leaves no
selection. Tag rules use the same short names as node rules, and Tag values and lists must match the current catalog. A
stale node index returns an assignment error.

The evaluator now parses each formula result once. File checks skip project tag formulas. Project checks evaluate the
catalog separately, and a proposed tag shares those results between requirements and invariants.

The 51-file test now opens the browser between syncs. The next sync evaluated zero files after an unchanged refresh and
one after editing a heading. Removing the record forced all 51 checks and produced the same warnings.

Fresh sync processes produced identical warnings, exit status and record bytes after the edit, after deleting the record
and after damaging a cached warning. This held for both the 51-file and the 500-heading fixtures. The earlier timings
and formula call counts predate the change to catalog evaluation.

After the final fix, `just check-fast` passed 1,359 Rust tests, including 20 evaluator tests and 105 sync tests, plus
the install recipe test. The Rust harness ignored 29 tests. All 21 strict OpenSpec checks passed. The maintainer's
`just check` remains pending.

### Third review

An omitted tag list stays absent after a description edit. An explicit `tags: []` stays present. The resolved list
includes required tags while the local contribution keeps only authored tags. The sync signature changed so the next
sync discards older diagnostics.

Templates reject invalid deadlines and report ambiguous deadlines in either entry order. The CLI checks preserved the
raw view bytes and skipped a deadline behind a false template condition. A tag can declare its own `name` for formulas
and invariants. The template variable `$name` still gives the intrinsic name.

The evaluator shares requirements across nodes with the same base and ordered tags. It compiles each new expression
individually when checking required formulas. A restore uses the proposed tag results for both the required value and
its invariants. The edit test confirmed that either failure leaves the configuration unchanged.

In a debug build with two Rayon threads, I ran sync twice per input, deleting the verification record before each run.
Each of 500 headings had one constant true invariant. With zero, 200 and 500 unused tags, the second runs took 0.588,
0.647 and 0.771 seconds. Before this round they took about 0.76, 0.94 and 1.09 seconds. These are individual samples.
The 51-file and 500-heading fixtures both produced identical warnings, exit status and cache bytes after an edit, a full
rebuild and recovery from a damaged warning.

`just check-fast` passed 1,362 Rust tests, including 21 evaluator tests and 105 sync tests, plus the install recipe
test. The Rust harness ignored 29 tests. The maintainer's `just check` remains pending.

### Fourth review

Rules now report a failed property only when they read or test that key. Dynamic membership waits for the selected
calculation in either declaration order. Local, inherited and calculated `3.0` values all passed floating-point division
in the CLI. The Inspector showed inherited visibility as false, left the local value blank and wrote no tag view. A
template reported division by zero for a failed calculation and a missing property for `null`. The new verification
signature discards older cached diagnostics on the next sync.

Sync reuses resolved requirements for nodes with the same base and ordered tags. Catalog evaluation groups formulas by
declaring owner and visits each receiver’s prototypes once. In a debug build with two Rayon threads, I ran three fresh
sync processes per input and deleted the verification record before each run. With one heading and 100, 200 or 400
unused tags that each declared a constant formula, median times were 0.323, 0.344 and 0.390 seconds.

The 51-file test counted 51 evaluations on the first sync, zero on replay, one after editing a heading and 51 after
deleting the record. In fresh processes the 51-file and 500-heading fixtures both matched full evaluation on warning
bytes, exit status and cache bytes after the edit and after recovery from a damaged warning.

I rebuilt the embedded evaluator and bundled format plugins. All 232 guest tests and doctests and three packaging tests
passed. Four Rust rename tests timed out on the first compiled run. With three test threads and two Rayon workers,
`just check-fast` passed 1,367 Rust tests, including 23 evaluator tests and 105 sync tests, plus the install recipe
test. The harness ignored 29 tests. The maintainer’s `just check` remains pending.

### Fifth review

Fixed choices preserve integer and floating-point values in local fields, inherited values and formula results. For a
stored invalid deadline, `in` reports presence in both formulas and rules. Typed reads, including `has()`, report the
same date error in both. The raw entry stays available through `node.views`. A declared `text` shadows the old paragraph
alias even when unset or calculated as `null`.

Optional formulas wait for the property reads they execute. Iteration and size wait for other calculations and omit the
current calculation from the map. Direct self-reads still report cycles. Both declaration orders passed CLI checks for
`exists`, `map`, `filter` and `size`. Required tags and commands now identify the prototypes that supplied them.

Evaluation checks tag membership directly in the catalog. The editor still lists available choices. With a debug build,
two Rayon workers, 500 headings and 500 unused tags, I timed six fresh sync processes per sort order with the
verification record removed. Median times were 897 ms when the tags sorted before `markdown.heading` and 890 ms when
they sorted after it.

The verification signature changed so the next sync recomputes older diagnostics. The 51-file and 500-heading fixtures
matched full evaluation on warnings, exit status and cache bytes after an edit and after recovery from a damaged record.
I rebuilt the guest packages and embedded evaluator. All 232 guest tests and doctests and three packaging tests passed.
`just check-fast` passed 1,368 Rust tests and the install test with three test threads and two Rayon workers. The
harness ignored 29 tests. The maintainer’s `just check` remains pending.

### Sixth review

A formula that hits its execution limit no longer spends the next file’s budget. With 5, 6, 7, 10 and 200 headings in
the second file, only the slow file warned. After the edit, incremental and fresh sync agreed. The next sync recomputes
diagnostics saved with the previous verification signature.

Dyn and Value formulas preserve strings such as `"3"` and `"false"`. Tag rules read finality, inherited children and
action names. Only cycle members fail as cyclic. Readers resume and report the cause if they read a failed property.
Iteration skips failed calculations and retains invalid stored values. When a tag view breaks, sync warns about missing
requirements on readable files, returns an error and leaves the previous verification record intact.

All six CLI cases passed. The 51-file and 500-heading fixtures matched fresh evaluation on warnings, status and cache
bytes after an edit and after recovery from a damaged record. I rebuilt the embedded evaluator and bundled format
plugins. All 233 guest tests and doctests and three packaging tests passed.

### Fast gate timing

The full gate retains 25 live Rust workspace tests for moves, renames and recovery. The fast gate skips those 25. I
compared test names with the previous run. All other passing tests still ran, including one renamed sync test. Four new
host tests passed.

With three test threads and two Rayon workers, `just check-fast` passed 1,347 Rust tests and the install test in 13 min
22 s. The harness ignored 29 tests. The CLI binary tests took 8 min 32 s, compared with 13 min 15 s in the previous
completed run. Machine load varied between runs. The maintainer’s `just check` remains pending.

### Seventh review

Invalid tag assignments and duplicate anchors no longer hide warnings from other files. Sync leaves the previous
verification record intact until the view is repaired. A required field in an unreadable view now reports the provider
error. Node rules can read declared children and actions. Origins identify the prototypes that supplied those lists,
requirements and rules.

Formulas receive `this` only when they use it as a variable. Tag rules receive only the names they read. A rule that
reads both names still observes the 1 MiB input limit. The next sync recomputes diagnostics saved with the previous
verification signature.

All six reproductions passed. After an edit and after recovery from a damaged record, the 51-file and 500-heading
fixtures matched fresh sync on warnings, exit status and cache bytes. With three test threads and two Rayon workers,
`just check-fast` passed 1,350 Rust tests and the install test in 10 min 21 s. The harness ignored 29 tests. The
maintainer’s `just check` remains pending.

### Shared property resolution

Tag creation, the Inspector, node and tag rules, and sync now use the same typed resolver for inheritance and required
values. The resolver looks up the declaration when the caller has none. A draft can inherit children and actions without
supplying them again. A test compares the same declarations through the draft, a derived tag, a node and a direct
lookup.

Formulas use one set of rules for short and qualified names. The evaluator sends only the fields read from `this` and
passes a node once when a rule uses both `node` and `entity`. Inputs of 1 MiB passed. Two bytes more produced the
expected error. An invalid required formula left its view and the previous verification record unchanged. Sync still
reported the other file’s requirement and invariant warnings. The next sync rebuilds diagnostics saved with the previous
signature.

Both fixtures matched fresh evaluation on warnings, exit status and cache bytes after an edit and after recovery from a
damaged record. With three test threads and two Rayon workers, `just check-fast` passed 1,353 Rust tests and the install
test in 7 min 43 s. The harness ignored 29 tests. All 235 guest tests and three packaging tests passed. The bundled
components matched the rebuilt files. The maintainer’s `just check` remains pending.

### Review of sync, tag drafts and formula inputs

Sync keeps invalid required formulas local to their views across reconciliation passes. It still checks references and
reports other files’ missing values and invariant failures. It keeps the last complete diagnostics record until repair.
One validator compiles required formulas for the catalog and its entries while checking each receiver’s scope. Proposed
edits still get fresh checks.

Preview and save resolve requirements on the proposed tag, including requirements from its selected tags. A round trip
preserved color, description, tags and an integer zero. Typed labels and explicit clears take precedence over display
text. CEL compares the same visible property values in either order. The tests cover nested maps, list membership,
unfinished calculations and comparisons that finish without reading a map.

The next sync recomputes diagnostics saved with the previous signature. In fresh processes the 51-file and 500-heading
fixtures matched full evaluation on warnings, status and cache bytes after an edit and after recovery from a damaged
record. A formula input of 1 MiB passed. Two bytes more produced the expected warning.

All 236 guest tests and doctests and three packaging tests passed. I rebuilt the embedded evaluator and verified the
bundled plugins against the rebuilt packages.

With three test threads and two Rayon workers, `just check-fast` passed 1,357 Rust tests and the install test in 8 min 2
s. The harness ignored 29 tests. The maintainer’s `just check` remains pending.

### Property comparisons, tag creation and child defaults

Comparing a property map with a different type no longer waits for unfinished calculations. Sync passed both operand
orders and nested comparisons. The next sync rebuilds diagnostics from the previous signature. The 51-file and
500-heading fixtures matched fresh evaluation on warnings, status and cache bytes after an edit and after recovery from
a damaged record.

Tag creation kept a score of 5 when a later choice supplied 10. Preview and save checked the proposed tag’s invariants.
Reopening preserved the valid rule. Invalid rules and attempts to supply provider commands left the configuration
unchanged. Child defaults now pass the same type and choice checks as local values. The tests cover replacement,
explicit clears and list union.

All 236 guest tests and doctests and three packaging tests passed. The embedded evaluator and bundled plugins matched
the rebuild. With three test threads and two Rayon workers, `just check-fast` passed 1,361 Rust tests and the install
test in 10 min 34 s. The harness ignored 29 tests. The run overlapped the superseded run for part of that time. The
maintainer’s `just check` remains pending.

### Formula inputs and provider failures

Custom formulas and built-in replacement now use the same local, inherited and provider values. A failed provider
affects reads that depend on it. A tag contributes its own list once. The next sync rebuilds diagnostics from the
previous cache signature.

The evaluator reports when an operation needs a missing property input. Preview asks for outstanding writable fields
after evaluating the draft. A fallback can satisfy the requirement. A failed calculation still blocks save. All 17 CLI
preview cases passed. The 51-file and 500-heading fixtures matched fresh evaluation on warnings, exit status and cache
bytes after an edit and after recovery from a damaged record.

All 237 guest tests and doctests and three packaging tests passed. The bundled plugins and embedded evaluator matched
the rebuild.

With three test threads and two Rayon workers, `just check-fast` passed 1,364 Rust tests and the install test in 10 min
3 s. The harness ignored 29 tests. The maintainer’s `just check` remains pending.

### Draft requirements and list formulas

`ardent-eval` now orders draft inputs and tells node creation, tag creation and requirement edits which fields still
need answers. The formula runtime records whether the executed branch read the property’s input. A branch that returns
an empty result without reading the input reports the missing required value. Scalar properties no longer expose a
union. Strict saves still reject unsatisfied requirements.

All 37 CLI preview cases passed. Rejected creations preserved the source and left no tag view. The 51-file and
500-heading fixtures matched fresh checks on warnings, status and cache bytes after an edit and after recovery from a
damaged record. All 238 guest tests and doctests and three packaging tests passed. The bundled plugins and embedded
evaluator matched the rebuild.

List formulas now build a union only when the requested inputs include it. With 500 headings and an inherited list of
1,000 integers, two warm debug sync runs of `this.value == null ? [1] : this.value` took 0.740 and 0.743 s. Before the
fix they took 1.202 and 1.204 s. The constant `[1]` took 0.731 and 0.738 s after the fix. Each run used a fresh process
with the verification record removed.

With three test threads and two Rayon workers, `just check-fast` passed 1,367 Rust tests and the install test in 10 min
16 s. The harness ignored 29 tests. The maintainer’s `just check` remains pending.

### Formula input dependencies

The runtime now checks whether an empty result depends on the property input. It keeps the original value and tests the
compiled formula with unresolved contributions under the same fuel budget. A comparison of the whole property can
request an answer. A decisive Boolean operand or a discarded list element can settle the result without one.

For node creation, `ardent-eval` follows prerequisites on each receiver. It reports independent calculation failures
before asking for answers and defers dependent checks. Tag drafts can check independent results while ordinary fields
remain unanswered. A pending tag selection still waits because it can change inherited declarations. Saves check every
requirement.

All 42 CLI preview cases passed. Whole-property equality and membership accepted 3 through creation and sync. Both
orders of the guard and the discarded list value rejected creation without changing source or writing a tag view. The
51-file and 500-heading fixtures matched fresh checks after edits and cache damage. All 239 guest tests and doctests and
three packaging tests passed. The bundled plugins and embedded evaluator matched the rebuild.

The sandbox denied a temporary file write in the Rust rename test. Outside the sandbox, `just check-fast` passed 1,369
Rust tests and the install test in 13 min 4 s with default concurrency. The harness ignored 29 tests. The CLI unit tests
took 9 min 44 s. The maintainer’s `just check` remains pending.

### Draft evaluation and stored strings

Ordinary evaluation now supplies the result and diagnostic. Only unanswered writable fields with empty results use a
separate interpreter and fuel budget to check whether an answer can help. An inconclusive check leaves the question
available. A supplied answer is non-null, and a nonempty map can contain an unknown key.

Declaration checks still validate all branches. Creation waits for properties read by the selected branch, including
reads that occur only when the runtime tries a supplied answer. This exposed and fixed a case where a guard hid a
prerequisite until the second field had a value. The YAML writer quotes strings that the reader could otherwise treat as
booleans in views and recovery records.

All 42 preview checks and six combinations of guards and prerequisites passed. The optional calculation with 16 items
allowed creation and sync. Five string inputs kept their types through creation and sync. The 51-file and 500-heading
checks matched fresh results after edits and cache damage.

The rebuild matched the embedded evaluator and bundled plugins. All 241 guest tests and doctests, three packaging tests
and 21 OpenSpec checks passed. After the last fix, `just check-fast` passed 1,372 Rust tests and the install test. The
harness ignored 29 tests. The shell reported 29 min 58 s elapsed, including a clock jump during the run. The CLI unit
tests reported 698 s. The maintainer's `just check` remains pending.

### Answers to required formulas

The runtime reuses an isolated interpreter for each formula. Ordinary evaluation and draft checks share result
conversion and record property reads. The evaluator checks the typed result against the declaration. If it still needs a
specific answer, it tries Boolean values or a fixed set of up to 16 scalar choices. It keeps the question available for
larger or open sets and when analysis reaches its execution limit. A save always checks the supplied input.

The CLI rejected the impossible question in both field orders with 0, 31, 32, 33, 50, 100 and 200 other fields. All nine
pairs of Boolean branch outcomes behaved as expected. Tests with 15, 16 and 17 choices confirmed the cutoff. Three
impossible creations left source and views untouched. Five valid inputs survived creation and sync. The 51-file and
500-heading fixtures matched fresh checks after edits and cache damage.

All 242 guest tests and doctests, three packaging tests and 21 OpenSpec checks passed. The bundled plugins and embedded
evaluator matched the rebuild. The sandbox denied a temporary file write in the Rust rename test. Outside the sandbox,
`just check-fast` passed 1,374 Rust tests and the install test in 10 min 6 s with three test threads and two Rayon
workers. The harness ignored 29 tests. The maintainer's `just check` remains pending.

The host supplies current reference targets to `ardent-eval`. Formulas on nodes and tags check each scalar or list
reference, including its target tag. The candidate outline replaces the current file during evaluation. Draft checks
count eligible answers after filtering. Sync reuses the whole-project result on a match and skips per-file reuse for
files that calculate references.

Tests cover impossible and last-choice answers at 15, 16 and 17 choices. CLI checks confirmed that rejected creations
left source and views untouched. Adding a target made a previously unavailable answer work. Changing a target tag in
another file produced the same warnings with warm and empty caches. The 51-file and 500-heading comparisons also matched
after edits and cache damage.

`just check-fast` passed 1,377 Rust tests and the install test with three test threads and two Rayon workers. The
harness ignored 29 tests. The run spanned a session interruption, so the elapsed time cannot be compared with previous
runs. All 21 OpenSpec checks passed. The maintainer’s `just check` remains pending.

The evaluator identifies reference dependencies for inline formulas, computed declarations and node-local properties.
For source actions the host replaces all edited outlines and tags together. If the set of targets or their tags changes,
it checks project tag invariants and all tracked files against the proposed revision. An empty set of eligible answers
still permits a valid calculated result. The sync cache version changed to discard stale warnings.

Regression tests cover deletion with and without invariants, workspace rename, scalar and list results from computed
declarations, and creation of a first heading that refers to itself. CLI replays confirmed that unrelated warnings allow
edits, node-local dependencies block deletion and restoring the target clears the warning. The 51-file and 500-heading
comparisons matched fresh sync after edits and cache damage.

`just check-fast` passed 1,381 Rust tests and the install test in 9 min 23 s with three test threads and two Rayon
workers. The harness ignored 29 tests. All 21 OpenSpec checks passed. The maintainer’s `just check` remains pending.

Source and workspace actions, Inspector view edits and changes to shared declarations now use one proposed revision
validator. It checks new failures in required calculations and invariants, including changes to reference targets in
other files. The evaluator rejects unanswered tag fields with no permitted value after checking whether a formula
supplies it.

Terminal replays confirmed that removing a required target tag and setting a local or inherited divisor to zero left
authored values unchanged. Removing an explicit tag that the node still inherited succeeded. A valid shared divisor
saved. Fresh and cached diagnostics matched after edits and cache damage for 51 files and for one file with 500
headings.

The validator reuses compatible compiled programs across files. Over four warm debug previews per case on 51 Markdown
files, the median fell from 3.874 s to 0.363 s for an unused reference formula and from 3.820 s to 0.365 s for a
required reference. The integer control took 0.272 s before and 0.281 s after.

The final just check-fast run passed 1,386 Rust tests and the install test in 9 min 8 s with three test threads and two
Rayon workers. The harness ignored 29 tests. The maintainer’s just check remains pending.

Project tags now report failed required calculations even when no node uses them. Preview and save ask for a pending tag
selection first if another field has no eligible answer. The evaluator checks the remaining fields after selection.
Direct edits and restores check the same proposed file as dependent calculations and invariants.

Shared tag edits reuse the catalog’s compiled formulas across files. The median time from Enter to the configuration
write over three warm debug Inspector saves with a required formula fell from 0.542 s to 0.492 s for one file, 2.418 s
to 0.513 s for 11 files and 9.838 s to 0.618 s for 51 files. With only a required integer, 51 files took 0.236 s, down
from 9.545 s.

The terminal rejected a zero divisor and a tag draft with no eligible color. Preview and execution protected a required
reference target. Cached and fresh warnings matched after edits and cache damage in 51 files and in one file with 500
headings.

The Rust rename test now waits for sync after both external edits. One earlier browser run stalled on shutdown while
Wasmtime released code in macOS libunwind. The test passed on rerun. The cause of the stall remains open.

The final `just check-fast` run passed 1,390 Rust tests and the install test in 8 min 34 s with three test threads and
two Rayon workers. The harness ignored 29 tests. The 243 guest tests, three packaging tests and 21 strict OpenSpec
checks passed. The maintainer’s `just check` remains pending.

### Validation before publication

The shared validator builds the current and proposed reference targets from the same source scan. Each revision uses its
own tag definitions and assignments to add named children. Only `@tags.yaml` supplies assignments. A deadline on the
same anchor no longer hides a tag. The new evaluation version discards warnings from the old collector.

The validator checks saved values and required calculations when a reader changes an integer bound or a Reference target
tag. Both writers recheck saved integers before publication. Tag deletion checks requirements and invariants on the same
resolved file. An incomplete scan blocks deletion when Ardent cannot verify the remaining requirements.

Ten terminal checks covered the shared anchor, valid and invalid limits, reference restrictions and deletion of a tag
that supplies a named child. Rejected edits preserved the original files. The cache replay, edit, rebuild and damage
checks passed for 51 files and for one file with 500 headings.

The deletion test counted one session and two proposed file evaluations for two files. In a separate debug run with 51
files, deleting an unused tag took 0.570 s from confirmation to the configuration write. The earlier run took 0.867 s.
Each timing is one sample.

The first fast gate exposed a fixture that marked its empty source set as incomplete. The fixture now distinguishes a
complete empty set from incomplete discovery. The latter test verifies that deletion leaves the configuration and the
tag view unchanged.

The final `just check-fast` run passed 1,394 Rust tests and the install test in 9 min 25 s with three test threads and
two Rayon workers. The harness ignored 29 tests. All 21 strict OpenSpec checks passed. The maintainer’s `just check`
remains pending.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The Inspector, sync and action checks now use `ardent-eval` to resolve typed values, origins and diagnostics without a
terminal document. Edits share a validation path and recheck rules before writing. The crate guide includes a runnable
ticket example.

Sync reuses verified per-file diagnostics under `.ardent/cache/` and keeps schema 1. Editing one of 51 files evaluated
only that file. Incremental and fresh diagnostics matched on both the 51-file and 500-heading fixtures, including
recovery from missing or corrupt records.

On 2026-12-21 the delegated `just check` passed after the last fix. Formatting, Clippy, the workspace build, 1,766 Rust
tests (including all 25 live rust-analyzer cases) and 11 recipe tests passed. Cargo marked 29 subprocess helpers
ignored. `just check-fast` passed 1,394 Rust tests and the install test. All 243 guest tests, three packaging tests and
the ticket example passed. The sync specification now covers diagnostic reuse, invalidation and recovery. All 20 strict
OpenSpec checks passed after archival.
<!-- SECTION:FINAL_SUMMARY:END -->
