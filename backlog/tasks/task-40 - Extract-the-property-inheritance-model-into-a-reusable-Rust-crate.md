---
id: TASK-40
title: Extract the property inheritance model into a reusable Rust crate
status: Done
assignee:
  - '@codex'
created_date: '2026-12-04 10:18'
updated_date: '2026-12-19 09:22'
labels: []
dependencies:
  - TASK-36
references:
  - openspec/specs/object-model/spec.md
  - openspec/specs/outline-browser/spec.md
  - openspec/changes/archive/2026-12-19-task-40-reusable-object-model
documentation:
  - backlog/docs/doc-3 - Ardent-architecture-migration-plan.md
  - backlog/docs/doc-4 - Ardent-architecture-analysis.md
type: task
ordinal: 40000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Extract Ardent's inheritance rules into a reusable Rust object model. The new workspace crate owns `Value` and an
extensible `ValueType` trait. Built-in types, native Rust structs, composite types declared at runtime and external
providers share one interface. The crate has no Ardent dependencies.

Every value type is an entity. Use the same prototype graph to resolve properties, named children, action declarations
and composite fields. Subtyping is nominal. A property accepts a value if its concrete type is the declared type or
inherits from it through any chain of `base` and ordered `tags`. Only value types qualify as supertypes.

This extends phase 1 of DOC-3. `ardent-core` adapts Ardent's declarations and values to the model. Ardent matches named
children in the outline and supplies source facts, provider results and formula results. Keep plugin execution, formula
evaluation, action authorization, transition checks and project storage outside the model as DOC-4 describes.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 An independent example uses only the model crate. It needs no outline, plugins, terminal or project files.
- [x] #2 Two tags share an ancestor. The example resolves `⁘issue.priority` once and keeps `⁘review.priority` distinct.
- [x] #3 The example shows which tag supplies a named child's default and how a local value overrides it.
- [x] #4 Ardent uses the model. Sync and reopen preserve values, permissions, data and first-route Inspector groups.
- [x] #5 The example registers a native Rust `Money` struct and reads an inherited value back as `Money`.
- [x] #6 The example defines `Person` and `Employee` at runtime from data and inspects their typed fields.
- [x] #7 `ValueType` defines validation, equality, parsing, formatting and an intrinsic default that may be absent.
- [x] #8 Types inherit fields via `base` and `tags`. The declared type's `property-base` sets the property's prototype.
- [x] #9 `Employee` has base `Person` and tags `Contactable` and `Taxpayer`. Properties of all three types accept it.
- [x] #10 Tests cover transitive subtyping and reject reverse assignment and unrelated types with identical fields.
- [x] #11 An `Employee` in a `Person` property must satisfy both inherited constraints and its own field constraints.
- [x] #12 Serializing a `Person` property in memory and reading it back preserves `Employee` and all its fields.
- [x] #13 Editing a field of an inherited composite replaces the entire value locally and leaves its source intact.
- [x] #14 Results identify each declaration's owner, first direct contributor and sources of the effective value.
- [x] #15 Tests cover prototype order, cycle rejection, replacement, typed list union, omission, clear and restore.
- [x] #16 Caller-supplied results distinguish formula failure from absence. `false`, `0`, `""` and `[]` stay present.
- [x] #17 Actions retain their grantors and local `enabled` setting. Requirements and rules retain their owners.
- [x] #18 Schema 1, plugin contracts, command behavior and recovery records match the TASK-64 baseline.
- [x] #19 The host and guest workspaces build. `just check-fast` runs the model tests.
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
1. Capture the TASK-64 comparison cases and add the independent model crate to the fast checks.
2. Implement the shared prototype walk, typed values, composite edits and resolution with tests.
3. Review the working ticket example and caller map with the maintainer before changing production callers.
4. Migrate one caller at a time, compare results, and verify both workspaces and project compatibility.

5. Fix review findings in order. Preserve known prototype facts, edit the resolved child value, check contribution
   ownership, enforce list subtyping and union constraints, adapt Ardent lists, bound serialization and validate empty
   declarations. Then speed up union and remove replacement history. Repeat the regression cases, guest build and fast
   checks.

6. Fix the second review in order. Check inherited validators and declarations, preserve native encodings and list item
   types, scope requirements to their contributors, validate nested types, then remove repeated ancestry walks and
   unused grant histories. Exercise the reported examples and rerun the fast checks.

7. Fix the third review in order. Validate intermediate list types, preserve Inspector routes before plugins resolve,
   reject configured integer registrations, reuse contributor ownership checks on broad hierarchies and simplify
   contribution storage. Repeat the boundary cases, ownership comparisons, bundle checks and fast tests.

8. Fix the fourth review in order. Keep contributing tags when registering Ardent types, round-trip floating-point
   values without losing their representation, share owner sets across sibling tags and test native ancestors with a
   different representation. Repeat the catalog comparisons, timing probes, package checks and fast gate.

9. Fix the fifth review in order. Validate field edits before native reconstruction, reject raw Ardent payloads that
   cannot round-trip and reuse each list item ancestry across inherited constraints. Test ordinary and child edits,
   codec boundaries and list hierarchies. Recheck timings, guest packages, documentation and the fast gate.

10. Fix the sixth review in order. Reject field edits that lose the concrete type. Check both values before public
    equality. Reuse checked type declarations within a validation. Test both edit paths, nesting boundaries and repeated
    records, then verify the benchmark, guests, documentation and fast checks.

11. Fix the seventh review in order. Count native reconstruction calls and verify that the test detects late validation.
    Index records by field identity, concrete type and typed equality keys during union. Share checked type orders
    across one resolution. Test fallback equality and per-property constraints, repeat the optimized benchmarks, then
    check guests, documentation and the fast gate.

12. Address the eighth review in order. Test invalid supplied results against a build that skips validation. Index
    built-in lists in unions, reuse inherited field declarations and check each property prototype once per operation.
    Exercise fallback equality, recursive types and invalid declarations, repeat the benchmarks and verify both
    workspaces and the docs.

13. Address the ninth review in order. Validate the declaring owner for default lookup and property encoding and
    decoding. Add the unordered pair regression before letting the built-in list and Ardent adapter opt into ordered
    indexing. Verify results, focused benchmarks, guest packages, the fast gate and the docs.

14. Fix the tenth review in order. Preserve command markers when a plugin is unavailable. Verify that an Ardent list
    union uses indexed item equality, then switch formula unions to a hash set. Check the regression tests against the
    previous behavior, compare list order and timings, and verify both workspaces and the docs.

15. Simplify the pending implementation while preserving behavior and diagnostics. Share adapter setup and type lookup,
    remove the redundant graph visitor and reuse checked types during validation. Compare outputs and performance with
    the reviewed code, then rerun the fast checks and verify guests and specs.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The maintainer approved the public API, working ticket example and caller map before migration. The model resolves
declarations, typed values and origins. Ardent supplies source and provider facts, evaluates formulas, authorizes
actions and owns storage.

The TASK-64 comparison tests passed for optional and deferred tags, shared properties, repeated view entries and edit
targets. When #urgent inherits #issue and both are listed in that order, the Inspector gives #issue precedence. The
model reports #urgent as the first route and #issue as the declaring owner. The standalone example recovered Employee ID
42 from a Person property and read the native budget as 25 USD.

The maintainer selected the first route for the Inspector. This changes one TASK-64 comparison. For #urgent followed by
#issue, group issue.priority under #urgent. Listing #issue first groups it under #issue. The declaration and edit target
stay on issue.priority.

The model uses indexmap to preserve named-child default order, Serde and serde_json for typed in-memory interchange, and
thiserror for structured errors. Both workspaces already used these dependencies. Ardent uses the shared walk and
contribution operations directly on catalog data to avoid duplicating a project catalog per receiver.

Compared the TASK-64 and TASK-40 debug binaries on the same schema 1 fixtures. LLDB counted calls to
Formula::evaluate_with_functions, CelEngine::instantiate and Instance::new. Cold sync and sync after changing the first
heading each made 1,504 evaluations for 500 headings and 257 for 51 files. Each started nine CEL instances and one
scanner. Unchanged replay made zero calls to all three. Both versions matched, including the 51-file project
reevaluating after one file changed.

The locked guest workspace passed 231 tests. Built the release components with WASI SDK 34 and ran all three packaging
tests. Only Markdown, Rust and YAML changed. The installed packages match the staged build.

Timed the debug binaries separately from LLDB with fresh caches. For 500 headings, TASK-64 took 5.480 seconds cold,
0.039 on replay and 1.084 after an edit. TASK-40 took 5.590, 0.039 and 1.173 seconds. For 51 files the same runs took
5.868, 0.029 and 0.552 seconds on TASK-64 and 5.728, 0.029 and 0.542 on TASK-40. Edit times are medians of five changes.
The 89 ms increase for 500 headings remains unexplained. Both binaries made 1,859 calls to
TagDefinitions::prototype_edges with one heading and 2,729 with four.

Both versions retained the schema 1 configuration bytes and warning counts across cold sync, replay and edits.
Comparisons covered group order, repeated view entries, hidden values after tag removal, reapplication, required child
defaults, raw formula inputs after reopen, grant restrictions, command arguments and recovery records.

The final RUST_TEST_THREADS=3 RAYON_NUM_THREADS=2 CARGO_BUILD_JOBS=2 just check-fast run passed outside the macOS
sandbox. It covered formatting, the ticket example, 1,303 Rust tests and the installation test. The harness ignored 29
subprocess entry points. The isolated run passed all 48 browser tests, including the Rust rename that timed out during
concurrent builds. All 20 strict OpenSpec checks passed.

The maintainer's full just check run and the OpenSpec archive in the implementation PR remain pending.

Addressed all ten review findings in order. Missing plugin tags no longer hide known computed fields or action
declarations. Grants still require complete information. Child field edits now resolve the parent's scoped default.
Siblings cannot supply values for declarations they cannot reach. List subtypes must preserve inherited item
constraints. Union checks the final value and isolates any error to that property. Ardent's list adapter keeps JSON
arrays and compares typed items.

Validation limits values to 31 levels so both encodings remain readable. Empty properties check the declared prototype
hierarchy. Union indexes items by concrete type and equality key when available. Replacement reads the last set or clear
without collecting earlier values.

The final just check-fast run after review passed 1,313 Rust tests and the installation test, with 29 ignored subprocess
entry points. It used three test threads and two Rayon threads outside the macOS sandbox. The release guest build
matched the staged packages byte for byte. All 231 guest tests, three packaging tests and 20 strict OpenSpec checks
passed.

For 2,000 distinct integers, median debug union time fell from 239.7 ms to 6.5 ms over three runs. With fresh caches the
500-heading sync took 5.946 seconds cold, 0.042 on replay and 1.202 after an edit. TASK-64 took 5.702, 0.054 and 1.124
seconds. For 51 files TASK-40 took 5.730, 0.029 and 0.536 seconds against 5.944, 0.028 and 0.521 for TASK-64. The
five-edit medians were still 78 ms and 15 ms slower respectively. All warning counts and schema 1 configuration bytes
matched. The maintainer's full just check run and the archive in the implementation PR remain pending.

Addressed all eight findings from the second review. Native types check inherited constraints. Assignment, default
lookup and serialization validate the same declaration. Native types keep their own codecs. Plain Ardent arrays reject
item subtypes that would lose their identity, while typed encoding preserves them. Empty records and lists check nested
type hierarchies.

Requirements now follow the same ownership rule as values. A separate probe checked 6,144 combinations of paths, tag
orders and contributions. In debug probes, 1,024 overrides of one inherited property took about 13 ms instead of 1,003
ms. Two thousand permission checks with 100 unrelated grants took about 17 ms instead of 158 ms. The Inspector still
collects grantors.

Three Rust language server tests timed out at default concurrency. With RUST_TEST_THREADS=3, RAYON_NUM_THREADS=2 and
CARGO_BUILD_JOBS=2, just check-fast passed 1,320 Rust tests and the installation test outside the sandbox, with 29
ignored subprocess entry points. All 231 guest tests, three packaging tests and 20 strict OpenSpec checks passed. The
release build refreshed the Rust format component. All five staged packages matched the workspace copies. The
maintainer's full just check and the OpenSpec archive remain pending.

Fixed all five findings from the third review. Every list checks its inherited item types, including those reached
through ordinary tags. The Inspector keeps issue.priority under #urgent when an unrelated plugin branch is unresolved.
Ardent rejects bounded integer and integer list registrations before changing the catalog. Register kind.unconfigured()
and validate with the configured property. Resolved properties now store contributions directly. Removed the unused
public Inputs wrapper.

Ownership checks pass each parent's visible owners to its children. The last child can reuse the set. Debug medians for
1,024 owners fell from about 337 ms to 14 ms for a ticket and from 338 ms to 20 ms for its child. A 512-level chain
adding two owners per level took about 27 ms. Separate checks passed for 12,288 list hierarchies, 23,040 combinations of
owners and contributions and 32,768 combinations of writes and requirements.

The parallel cross-file Rust rename test reported a busy project. The complete just check-fast rerun outside the sandbox
with RUST_TEST_THREADS=1, RAYON_NUM_THREADS=2 and CARGO_BUILD_JOBS=2 passed 1,323 Rust tests and the installation test.
The harness ignored 29 subprocess entry points. All 231 guest tests, three packaging tests and 20 strict OpenSpec checks
passed. The release build refreshed the Rust format component and all five packages matched. The maintainer's full just
check and the OpenSpec archive remain pending.

Fixed all four findings from the fourth review. Registered types keep contributing tags from project extensions and skip
optional applications. The number adapter preserves floating-point samples such as 1.0 and -0.0 when encoding and
decoding. A separate check confirmed that 4,106 finite values retained their exact bits. The native Person test verifies
that a blank name on an Employee record fails validation and leaves the previous employee intact.

Sibling tags share a set of visible owners until a branch changes it. The debug median for 1,024 siblings overriding one
property each fell from about 294 ms to 20 ms. Separate checks passed for 55,808 ownership cases and 12,288 list
hierarchies.

With RUST_TEST_THREADS=1, RAYON_NUM_THREADS=2 and CARGO_BUILD_JOBS=2, just check-fast passed 1,326 Rust tests and the
installation test outside the sandbox. The harness ignored 29 subprocess entry points. All 231 guest tests, three
packaging tests and 20 strict OpenSpec checks passed. The release build refreshed the Rust format component. All five
packages matched. The maintainer's full just check and the OpenSpec archive remain pending.

Fixed all three findings from the fifth review. Ordinary and named-child edits check the field before native
reconstruction and validate the result before assignment. The Ardent adapter rejects raw unsigned integers that fit in
i64 and raw range strings that decoding would change. Model::parse normalizes text input.

Each list reuses the item type's ancestors across inherited constraints. The debug median for 512 distinct constraints
fell from about 418 ms to 6.2 ms. Separate checks passed for 12,288 list hierarchies, 4,106 finite floats, native edit
ordering and integer and range round trips.

With RUST_TEST_THREADS=1, RAYON_NUM_THREADS=2 and CARGO_BUILD_JOBS=2, just check-fast passed 1,329 Rust tests and the
installation test outside the sandbox. The harness ignored 29 subprocess entry points. All 231 guest tests, three
packaging tests and 20 strict OpenSpec checks passed. All five rebuilt packages matched. The maintainer's full just
check and the OpenSpec archive remain pending.

Fixed the three findings from the sixth review. Ordinary and named-child edits reject a rebuilt native value that loses
the edited field's concrete type or changes its presence. A native Person field retained an Employee with ID 42 through
editing and decoding. Model::equal now validates both operands. Separate checks passed for 99 comparisons of nested
records and lists at depths 1 through 33 and for 12,288 list hierarchies.

Validation reuses each type's prototype order within one call and checks every payload. In the debug benchmark with 500
records and 128 inherited constraints on an absent optional field, the median fell from about 635 ms to 2.45 ms. A
regression test verifies that the last invalid record still fails.

With RUST_TEST_THREADS=1, RAYON_NUM_THREADS=2 and CARGO_BUILD_JOBS=2, just check-fast passed 1,332 Rust tests and the
installation test outside the sandbox. The harness ignored 29 subprocess entry points. All 231 guest tests, three
packaging tests and 20 strict OpenSpec checks passed. All five rebuilt packages matched. The maintainer's full just
check and the OpenSpec archive remain pending.

Fixed all three findings from the seventh review. The native edit test counts reconstruction calls for both ordinary and
named-child edits. It caught a temporary build that validated the field too late. A separate test caught a build that
skipped record indexing.

Record union uses qualified field identities, concrete types and nested equality keys. It falls back to typed comparison
if a field lacks a key. Across 960 records, the 288 results matched direct comparison byte for byte. Resolution now
shares checked type orders while enforcing each property's constraints. A test with 500 defaults and one assignment
reduced checks of the nested declaration from 1,001 to one.

In optimized local benchmarks, union of 2,000 distinct records fell from 128.16 ms to 2.12 ms. Resolving 500 empty
properties with 128 inherited item constraints fell from 75.83 ms to 0.30 ms.

With RUST_TEST_THREADS=1, RAYON_NUM_THREADS=2 and CARGO_BUILD_JOBS=2, just check-fast passed 1,334 Rust tests and the
installation test outside the sandbox. The harness ignored 29 subprocess entry points. All 231 guest tests, three
packaging tests and 20 strict OpenSpec checks passed. All five rebuilt packages matched. The maintainer's full just
check and the OpenSpec archive remain pending.

Fixed all four findings from the eighth review. Supplied results now have regression coverage for wrong types, invalid
payloads and a failed property check. The test caught a temporary build that skipped validation. Union indexes ordered
built-in lists recursively and retains custom equality for values without keys. Nested lists round-tripped at depths 2
through 31 and failed validation at 32 and 33.

A resolution now builds each type's inherited field map once and checks each distinct property prototype once. Separate
counters confirmed both counts across 500 properties of two types sharing one prototype. Checks start fresh on the next
resolution. In optimized local runs, union of 2,000 records containing empty lists fell from 150.22 ms to 2.77 ms.
Validation of 2,000 records with 128 inherited optional fields fell from 38.96 ms to 2.35 ms. Resolving 500 properties
with a shared 128-level prototype fell from 14.04 ms to 0.26 ms.

With RUST_TEST_THREADS=1, RAYON_NUM_THREADS=2 and CARGO_BUILD_JOBS=2, just check-fast passed 1,334 Rust tests and the
installation test outside the sandbox. The harness ignored 29 subprocess entry points. All 231 guest tests, three
packaging tests and 20 strict OpenSpec checks passed. All five rebuilt packages matched. The maintainer's full just
check and the OpenSpec archive remain pending.

Fixed all three findings from the ninth review. Default lookup, encoding and decoding now check the declaring owner's
base and tags. All seven property operations agreed across 15,625 prototype graphs, including 6,064 missing ancestors
and 8,754 cycles.

The new unordered pair test caught a temporary build that indexed every list in item order. The model list and Ardent
adapter now opt into ordered indexing. Across eight orderings of 1,008 records in total, the adapter produced the same
bytes as direct typed comparison. An optimized local benchmark combining 2,000 records with empty Ardent lists fell from
145.87 ms to 2.96 ms.

With RUST_TEST_THREADS=1, RAYON_NUM_THREADS=2 and CARGO_BUILD_JOBS=2, just check-fast passed 1,335 Rust tests and the
installation test outside the sandbox. The harness ignored 29 subprocess entry points. All 231 guest tests, three
packaging tests and 20 strict OpenSpec checks passed. All five rebuilt packages matched. The maintainer's full just
check and the OpenSpec archive remain pending.

Fixed all three findings from the tenth review. The Inspector reads command and action markers from the same known
prototypes. Commands retain `>` while a required plugin is unavailable, and grants still require the complete graph. The
new test reproduced the incorrect `#` marker before the fix.

The adapter test now resolves a union of registered Ardent lists. It detected three direct comparisons in a temporary
build that disabled adapter indexing. The indexed build combined 2,000 lists into 1,000 distinct lists without direct
item comparisons.

Formula unions now use a hash set to track items and preserve their first occurrence. Both numeric orderings and 560
string unions matched the expected values. In two optimized local benchmarks with four overlapping lists of 1,000 items
each, median times fell from 784 to 627 microseconds and from 792 to 573 microseconds. Four lists of five items took 0.3
to 0.4 microseconds longer.

With RUST_TEST_THREADS=1, RAYON_NUM_THREADS=2 and CARGO_BUILD_JOBS=2, just check-fast passed 1,337 Rust tests and the
installation test outside the sandbox. The harness ignored 29 subprocess entry points. All 231 guest tests, three
packaging tests and 20 strict OpenSpec checks passed. All five rebuilt packages matched after refreshing the Rust
plugin. The maintainer's full just check and the OpenSpec archive remain pending.

Simplified type registration and shared the initial model setup across six adapter tests. Removed a redundant prototype
visitor and reused each checked type during validation. The reviewed and simplified builds agreed on 98 model cases and
1,102 Ardent cases, including error details. In an optimized local benchmark, median validation time for 2,000 integers
fell from 181 to 80 microseconds and for 2,000 subtype records from 1,142 to 787 microseconds.

With RUST_TEST_THREADS=1, RAYON_NUM_THREADS=2 and CARGO_BUILD_JOBS=2, just check-fast passed 1,337 Rust tests and the
installation test outside the sandbox. The harness ignored 29 subprocess entry points. All 231 guest tests, three
packaging tests and 20 strict OpenSpec checks passed. All five rebuilt packages matched. The maintainer's full just
check and the OpenSpec archive remain pending.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Extracted `ardent-model` so Rust callers can resolve typed properties, named children, grants and obligations without an
Ardent project. Ardent keeps its provider, formula, authorization and storage responsibilities. The Inspector now groups
inherited properties under the first direct route and preserves the edit target. The ticket example and contributor
guides show how to extend the model and its adapters.

On December 19, 2026, the maintainer delegated the final `just check` run. After the Clippy fix in the missing-prototype
test, formatting, Clippy, 1,684 workspace tests, the workspace build and 11 recipe tests passed. The harness marked 29
subprocess entry points ignored. The run used two test threads, two Rayon threads and two build jobs outside the
sandbox.

`just check-fast` also passed, as did 231 guest tests, three packaging tests and 20 strict OpenSpec checks. All five
rebuilt packages matched. Synced the object model and Inspector specifications and archived the change.
<!-- SECTION:FINAL_SUMMARY:END -->
