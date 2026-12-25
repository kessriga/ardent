---
id: TASK-68
title: 'Use one CEL analysis for declarations, evaluation and property renames'
status: Done
assignee:
  - '@codex'
created_date: '2026-12-18 01:15'
updated_date: '2026-12-25 11:45'
labels: []
dependencies:
  - TASK-66
  - TASK-67
references:
  - AOM.md
  - openspec/specs/computed-node-properties/spec.md
  - openspec/specs/node-tags/spec.md
  - openspec/specs/plugin-value-types/spec.md
  - wit/computed/computed.wit
  - openspec/changes/archive/2026-12-25-task-68-cel-analysis
documentation:
  - backlog/docs/doc-3 - Ardent-architecture-migration-plan.md
  - backlog/docs/doc-4 - Ardent-architecture-analysis.md
type: task
ordinal: 68000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Formula and rule evaluation must agree on what each declaration makes available. Give CEL the scoped environment and
observe the reads it performs. Keep invalid properties editable. Validate proposed property renames normally and leave
the authored CEL unchanged.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The investigation corpus passes through declaration loading, editing and execution.
- [x] #2 Callers share declaration checks. CEL execution alone determines the inputs and dependencies a formula reads.
- [x] #3 Property formulas preserve local reads, inheritance, null results, cycle checks and required inputs.
- [x] #4 Invariants allow optional guards and exclude time and arguments. Only Boolean true satisfies a rule.
- [x] #5 Preconditions share a fresh clock per check and typed arguments. Only discovery may defer missing inputs.
- [x] #6 A rename preserves CEL text and validates the proposed project. Later lookups report errors when reached.
- [x] #7 Rename tests cover project and local names, quoted lookups and collections with unrelated fields.
- [x] #8 Changes to scope, declarations, action signatures or providers invalidate incompatible programs.
- [x] #9 Host and guest tests reject effects, dynamic errors and exhausted budgets with the shipped evaluator.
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
### Revised implementation plan for TASK-68

**Save each authorized edit that Ardent can represent and safely persist. Report semantic errors on the resulting
entities.** Ardent never needs to determine what the reader must enter to make an entity semantically valid.

Ask only for inputs that the action or format needs to construct the result. Creating a Markdown heading can require its
title. A tag that requires `review.priority` adds no question. After creation, a missing priority appears under the new
node in the error outline. Assigning the tag has the same effect. Adding a requirement changes the declaration alone.
Keep inherited values live and leave existing local values untouched.

#### What we could delete

- Remove comparisons of old and proposed invariant failures. Delete `ObservedMaps`, hashes of supplied inputs and format
  results, and path remapping used only to compare failures. Skip the proposed execution trace for comparing
  declarations.
- Remove checks that reject a save because a required value, formula or invariant fails on a node, tag, inheritor,
  parent or reference user. Remove scans of proposed files whose only purpose is to reject those errors.
- Remove domain property questions from node and tag creation and tag assignment. Remove bulk replacement prompts,
  automatic writes of defaults to existing nodes and the repeated draft evaluations that choose the next question.
- Once those callers are gone, remove `DraftInputs`, draft property slot tracking, guest read lists and host bindings
  used only to select questions. Check each use of contribution reads before pruning them. Tag prototypes can leave
  inputs to their instances.

Keep action arguments, format inputs, explicit typed values, permissions, preconditions, reference and anchor updates,
stale edit checks, atomic writes and recovery. Keep lazy CEL reads, pending calculations, cycle detection, evaluation
limits and diagnostic caching. Decision 13 still applies.

#### Implementation order

1. **Define the boundary.** Revise the Ardent Object Model, TASK-68 OpenSpec change and guides. Distinguish inputs
   needed to execute an action from requirements on effective property values. Use separate Rust types for these roles.
   Keep checks for malformed storage, duplicate identities and values the writer cannot represent.
2. **Make errors visible and repairable.** Use structured causes and dependency paths for plugin values, templates and
   CEL. Show node issues in the Inspector and `E` outline. Give declaration errors on unused project tags their own
   section in the error outline. Keep invalid project rules editable. A broken precondition blocks its action. A false
   precondition describes availability and adds no data error.
3. **Prove that incomplete entities reopen.** Test absence, explicit clearing with `owned-empty`, empty Strings and
   Lists, restored inheritance, invalid formulas, zero and false. Preserve the difference between clearing a value and
   restoring inheritance. Verify that repair clears the error after sync and reopen.
4. **Make invariants diagnostic.** Remove failure comparison from the shared save paths. Other callers of
   `validate_change` also check property formulas and tag requirements. Separate those callers before deleting the
   shared function. Allow new, changed and existing violations. Keep checking grants and applicable preconditions on
   current inputs before each action, including each step of a hosted plan.
5. **Make property requirements diagnostic.** Allow edits, renames, restores, moves and deletions that leave invalid
   effective values. Preserve CEL text on rename. Verify that affected parents, inheritors and other files report the
   errors. Keep checks and rewrites needed to preserve references and view entries.
6. **Simplify creation and assignment.** Limit outstanding questions to construction inputs across the terminal, CLI and
   hosted agent. Accept explicit valid bindings. Remove automatic filling and the draft tracking listed above. Verify
   that an unsatisfiable formula cannot prevent creation and that adding a requirement writes no node values.
7. **Separate publication from reporting.** A successful write stays successful when diagnostics follow. Keep refresh
   and recovery failures distinct. Preserve the standalone sync exit policy for declaration errors and warnings. Remove
   obsolete candidate evaluation without dropping structural checks or staged updates.
8. **Verify the full workflow.** Test save, reopen, inspect, repair and repeat sync across the terminal, CLI and hosted
   plans. Cover blocked actions, stale edits, cross-file moves and interrupted writes. Rebuild the guest and replay the
   TASK-66 corpus. Validate OpenSpec and time `just check-fast` after code changes. Keep it under ten minutes and
   reserve `just check` for the maintainer at finalization.

This plan supersedes all earlier plans. The checks recorded below cover the previous behavior.

### Superseded implementation plan for TASK-68

**Ardent supplies the environment. CEL evaluates the expression. Ardent observes the execution.** No Ardent-specific
analysis of expression structure may determine which runtime values are available.

A successful evaluation covers the inputs it used.

#### 1. Agree on the behavior and preserve the evidence

Revise Decision 13 and the Ardent Object Model (AOM) rules for required formulas. A requirement describes the value an
entity needs. A formula error leaves that requirement unsatisfied. Preserve the entity, declaration, formula and local
inputs. Let the reader save, reopen and repair the formula even when it fails to compile or evaluate.

Check syntax, names, allowed inputs, pure calls and types the upstream checker handles directly. Report declaration
errors immediately and never run an invalid program. Report data-dependent errors when evaluation encounters them. A
formula may guard an optional input. An unread branch creates no requirement. With no receiver, defer the result check
until one exists.

Update the proposal, design, checklist and four deltas in `openspec/changes/task-68-cel-analysis`. Cover evaluation and
requirements in `computed-node-properties`, references in `node-tags`, repair and diagnostics in `outline-browser` and
reporting in `sync`. Replace the collection analysis rules in AGENTS.md with the invariant above. Preserve all 88
TASK-66 cases. Record whether each should fail at declaration, fail on specific inputs or succeed, with a reason for
each change. Keep the original measurements intact.

#### 2. Prove one precondition through the packaged guest

Exercise the real action binding, internal WebAssembly interface, computed guest and host with the pinned `cel` and
`cel-core` crates. Use the same declaration for the argument and the lookup.

```cel
arguments.property != property(task.count) || arguments.value >= 0
```

Reject a negative count, accept zero and leave `review.count` unaffected. Check `type()`, field access, string indexing,
`has()`, missing names, shadowing, inherited and node-local owners, and `property('utils.checkbox.is-checked')`. Measure
the large catalog, memory, input bytes and fuel. The native experiment covers only the two crates in isolation. Resolve
guest incompatibilities before deleting working paths. Keep one compiler policy across all callers.

#### 3. Bind native property arguments and validate proposed renames

Derive the checking environment and runtime values from the same scoped declarations in `ardent-eval`. Construct the
same `ardent.Property` value for every reference to a declaration within a revision. CEL compares fields, so include
owner identity and keep receiver values and the proposed `arguments.value` separate. Expose `name`, `qualified_name` and
a bounded `properties` map for dynamic metadata. Avoid recursive expansion. Register `task.count` as a qualified CEL
symbol and resolve quoted names through the same catalog. Return an error for an unknown or ambiguous lookup.

Switch directly to the new contract at version 0.0.0. Update affected files in `examples/`, documentation and test
fixtures in place. Skip version markers, migration tools and compatibility modes. Use `property(task.count)` for a
declaration comparison. Cover the negative value case so a comparison with a plain string cannot silently disable the
example guard.

Keep formulas and rules unchanged on rename. Validate the proposed project. Report a newly reached failure on the
affected receiver or invocation. Cover both project and node-local declarations after reopening.

#### 4. Keep invalid values visible and limit the effect of a failure

Reuse `ResolvedProperty.effective` to distinguish a value, successful absence and an error. A failed calculation carries
its cause. Never substitute a previous value, local contribution or default. Report an unsatisfied requirement alongside
its cause without counting the same failure twice. A successful `null` means absence. Absence, empty text and empty
lists cannot satisfy a requirement. Zero and false can.

Replace the all-branches dependency proof in Core and the draft ordering that consumes its depths. Use the evaluator's
actual reads to detect cycles and refresh affected receivers, including inheritors and parents after child edits. Keep
pending inputs distinct from failures. Ask for writable missing requirements as needed. Never prompt for a replacement
for a broken calculation. Preserve local `this.value`, replacement, union and template behavior.

A formula failure alone must leave the project open for edits. Let readers fix one error while others remain. Propagate
the failure to calculations and actions that need that value. Keep independent actions available. Enforce permissions
and applicable invariants and preconditions before writing. Only Boolean true satisfies a rule. A rule cannot hide a
failed read with a presence test. Recheck current typed arguments and one fresh clock per action check. Only discovery
may defer unanswered arguments. Invariants cannot read time or arguments.

#### 5. Remove the second interpreter

Keep the scoped program, upstream declaration checks, original source locations and bounded execution. Use `cel-core`
for early diagnostics and `cel` for execution. Check both against the same source. If a valid bundled formula needs a
custom interpreter to pass the checker, revisit the checker choice before proceeding. Let CEL request the receiver,
collections, individual fields or complete maps when it needs them. Use executed reads for scheduling and failure
handling. Compare full and requested inputs for equal results or errors, including unrelated failed providers, child
filters and empty collections.

Decouple numeric dispatch from predicted values and retain exact mixed integer arithmetic, list and string operations,
plugin calls and legacy conversions. Then delete `guests/computed/src/check/refine.rs` and `check/refine/`, including
branch simulation, collection positions and choice budgets. Remove obsolete selector and absence predictions from
`wit/computed/computed.wit` and both bindings. Keep regressions for observable behavior. Add no replacement expression
tree, fork or fallback evaluator.

#### 6. Expose detected errors and support repair

Carry one diagnostic per failure through evaluation, sync and browsing. Include the owner, property or rule, affected
file and node when available, source location when known and cause. Reuse the Inspector, project and document messages.
Show a read-only list of detected errors that opens the affected declaration and a count in the message bar. Mark failed
required and optional properties as invalid in the Inspector. Keep independent results available. Replace stale entries
on refresh and clear them on repair. Preserve sync failure for declaration errors and warnings for external invariant
violations. A false precondition alone is an action refusal.

Save a broken required formula and reopen the project. Verify that the node, formula and local input survive, a
dependent action fails, an independent edit succeeds and a repair restores the value and clears the error. Also test a
dynamic predicate with no children, then a child that triggers a type error. Verify the count and navigation. Do not
execute actions or invent missing arguments to populate the list.

#### 7. Extend the proven binding to other entities

Use the same native structs for other exposed entity kinds, starting with `tag()` and `action()`. Check node aliases,
provider calls, presence and map operations before changing any existing input. Keep iteration and membership on real
maps. Check `type(node)` and `size(node)` in bundled formulas and update affected uses directly.

#### 8. Verify the replacement as a whole

Update examples, the evaluator guide, guest documentation, fixtures and README. Rebuild and package the guest with the
host. Key reuse by source, scope, declarations, result policy, action and provider signatures and language version.
Invalidate incompatible compiled programs and sync diagnostics. Never cache a precondition result or clock reading.
Verify scope, provider and action changes, repeated sync, budget exhaustion and recovery. Run the corpus through load,
edit and execution with real schemas. Compare fuel and memory with the baseline. Format Markdown and run strict OpenSpec
validation. Time `just check-fast` after code changes and keep it under ten minutes. If a run reaches ten minutes, move
slow overlapping cases to the full gate and time the fast gate again. Keep the current regressions. Reserve `just check`
for the maintainer at finalization. Archive only after reviewing the new evidence.

### Earlier implementation plans and review history

1. Reuse the 88 TASK-66 cases and measure the cost of passing real schemas before changing the guest interface.
2. Check types and reads in the computed guest. Compile with the shipped evaluator and verify its limits.
3. Bind each declaration in its own scope and reuse compatible analysis for validation, evaluation and rename checks.
4. Report static errors during sync, keep saved optional formulas repairable and block dependent actions.
5. Verify the corpus, rename safety, cache invalidation and recovery using the OpenSpec checklist.

Resolve review findings in order. Protect local renames, separate browser and sync verification, validate tag
assignments and bind local identities. Check list results and map keys, reuse invariant bindings, preserve diagnostic
locations and run the corpus on production bindings.

Third review. Bound browser memory per node. Check conditional calls and list transformations, reject floating-point
remainders and duplicate map keys, then test mixed signed and unsigned addition at the boundary. Rebuild the guest and
verify each case with the CLI.

Fourth review. Keep dynamic arithmetic independent of unrelated declarations. Allow repairs to saved union formulas.
Check conditional selectors and nested operations on mixed lists. Hide internal node data and stabilize whole-node
reads. Release unused validation instances. Rebuild the guest, run the fast checks and repeat the browser and memory
probes.

Fifth review. Fix dynamic arithmetic, conditional selections, mixed lists, unsupported constructors, signed Range
endpoints and mixed integer arithmetic in order. Limit the live evaluators for the tag catalog. Rebuild the guest and
verify the CLI, browser memory and fast checks.

Keep Decision 13. Reproduce lost element types, impossible branch pairs and repeated work in nested maps. Share type
refinements across selectors, calls and results. Rebuild the computed guest, compare the 88 cases, and run the fast
checks.

Preserve finite alternatives and their conditions throughout the CEL adapter. Then address required null results,
filters, computed keys, guard identity, guarded branches, Range endpoints, repeated operand fuel and shared compilation
scopes in that order. Test the rebuilt component, CLI and resource limits.

Time just check-fast after each change. Keep the gate under ten minutes by moving expensive overlapping end-to-end cases
to just check, then verify the retained coverage and elapsed time. Record this rule in AGENTS.md.

Resolve iteration conditions inside the loop that owns them. Carry the matching inputs into both branches, including
constant results and required nulls. Then check computed keys, filters and exact map fields. Match repeated operands
before forming pairs and share qualified declarations across owners. Exercise the shipped guest and CLI, repeat the fuel
and memory probes and time the fast gate.

Repair runtime type tests and mixed Integer arithmetic. Check each scanner’s file formulas in its own scope. Preserve
finite keys, folded comparisons and ordered filters. Bound work for nested projections and late property lookups. Test
the eight cases with the shipped guest and time just check-fast.

Compare equivalent formulas and their guest budgets. Bind file rules and properties in each scanner’s scope. Share
expression facts across predicates and property reads, unify numeric promotion, then rebuild the guest and verify the
corpus and timed fast gate.

Check that declared dependencies include each property read at runtime. Resolve type aliases and allow absent source
ranges. Preserve known reads through containers. Bound work for membership and Boolean expressions, then report unknown
arguments at their use. Rebuild the guest and time the fast checks.

Compare guards by syntax and lexical scope. Use one expression analysis for types, collection positions, receiver
origins and reads. Bound arithmetic work when selection needs no exact key. Distinguish argument presence from property
selection. Test the shipped guest, rename protection, CLI sync and the timed fast gate.

Enforce the invariant that static facts cover every executable result and read. First preserve list positions and CEL
numeric map keys. Then bound independent arithmetic while retaining selector types and Range endpoints. Complete
predicate equality, distinguish key iteration and collection size from value reads, and check the rebuilt guest, CLI and
timed fast gate.

Give each CEL operation one definition on the parsed tree. Compare full and requested inputs before changing selection.
Unify collection reads and keys, bound combinations, preserve range and index information, then check catalog lookup and
remove duplicate operation handling.

Preserve reads and rename checks when a Boolean operand fails. Reject invalid map keys, then use key types, bounds and
evaluator conversions during lookup. Count candidate pairs before comparing them. Check the shipped guest, CLI sync and
the timed fast gate.

Treat operations as fallible until proven safe. Unify validation and selection for map keys, including unsigned Integer
inputs. Use one CEL scalar representation for literals, conversions and arithmetic. Test each step and verify the
embedded evaluator, rename protection, CLI sync and timed fast gate.

Fix the five review cases in order. Match the editor’s syntax rules and keep saved formulas repairable. Reject
guaranteed duplicate keys. Narrow filters by the types CEL receives. Share conditions across equivalent field
selections. Bound membership work and verify the 100-item case. Check the rebuilt component, CLI and timed fast gate.

Resolve each reference once on the parsed tree. First protect absolute names from loop variables and test both rename
writers. Then share the resolved receiver across conditions and keys. Check duplicate keys across compatible branches.
Finally index computed keys, verify the compilation budget and run the timed fast gate.

Resolve absolute function calls, then classify absolute receiver errors. Match local bindings within equivalent
comprehensions. Check repeated computed keys before comparing their alternatives, then carry field identity through
conditional choices. Limit Number overloads to possible inputs and verify the same fuel boundary in both catalogs. Run
the timed fast gate.

Keep resolved facts until the operation that changes them. Route absolute type calls through the same runtime handler,
use resolved values in conditions, preserve identities independent of a loop, separate Boolean map tests from ordered
results, and exclude irrelevant Number operators for list indexes. Rebuild the guest, compare requested inputs with
complete inputs, recheck both catalog budgets and time the fast gate.

Make resolved facts authoritative. Check result constraints for Dyn, Value and Node. Reconcile preliminary operator
errors with resolved operand types. Keep receiver identity through selections. Remove speculative numeric operator
registration, then verify both catalogs, compare complete and requested inputs and time the fast gate.

Finish resolved list operations and their diagnostics together. Apply the same rule to Boolean conditions. Preserve
known receiver positions through selections that keep order. Attach function errors to their own call sites. Compare
equivalent selectors across operations, verify requested inputs and rename protection, then time the fast gate.

Keep child positions only through filters that preserve them and test deletion preview and rename checks. Retire
superseded field errors, then check mixed map lookups against their resolved key types. Report original locations for
forbidden calls and invariant inputs. Rebuild the guest, compare complete and requested inputs and time the fast gate.

Use resolved identities for nested comparisons and preserve source text for diagnostics. Reject unsupported cel.bind,
separate type constants from runtime inputs, carry selected scalar identities into comparisons, unify equivalent calls
and property presence checks, then locate constant rule failures. Rebuild and compare the shipped evaluator with
complete and requested inputs and time the fast gate.

Keep resolved identities and dependencies across scope transfer, branches and selection. First propagate failed
calculations on whole-map reads and verify deletion stays blocked. Then carry property bindings into the checker, retain
identities shared by conditional branches and resolve mapped operations at known positions. Verify the shipped
evaluator, compare complete and requested inputs and time the fast gate.

Enforce the invariant in Rust types. Record failed property reads in rules, then bind identities and dependencies
together for guards and keys. Preserve projected operations through list selection and joins, unify receiver identities
and add order and equivalence regressions. Rebuild and compare the shipped component, check its fuel budget and time the
fast gate.

Close the four Rust review findings in order. Encode valid CEL purposes in the shared interface, bind each formula to a
program at construction, carry pending reads through typed errors and preserve compilation causes in the cache. Add
regression tests, rebuild the guest, compare the shipped component and time just check-fast.

Preserve collection identities through selection, then keep Boolean identities across branches and normalize scalar
equality. Check each case in conditions and map keys. Keep the original text for built-in formula errors. Evict obsolete
invariant programs by scope and verify reuse across documents. Rebuild the guest and time the fast gate.

Define which CEL facts survive an operation and when equivalence remains unknown. Add generated regression tests with
proptest, then implement the compact Boolean, list and field analysis. Reuse cel-core references where they identify
calls unambiguously. Verify the rebuilt guest, requested inputs, corpus and fuel limits before considering a Boolean
decision diagram.

Keep the conditions for each successful outcome and each failure. Add regressions and generated checks for skipped
operands and missing keys. Model conditional failures, fix both Boolean paths, share branch analysis with map
selections, then share literal selector comparisons with single-item membership. Rebuild the guest, replay the corpus
and time the fast gate.

Keep failure conditions independent of the conditions for successful values. Reproduce the reversed precondition and the
rejected required formulas. Handle selection failures in one place, distinguish certain misses from unknown values and
expand the generated read checks. Rebuild the guest, rerun the comparison cases and time the fast gate.

Keep static types when a lookup fails. Extend the invariant and reproduce the three review cases. Separate declaration
checks from successful values, preserve failed conditions across branches, then require lists and maps to finish
construction before selection. Extend generated read checks, rebuild the guest, compare both input sets and time the
fast gate.

Retain both branch types during validation while restricting runtime values. Reproduce the three findings first. Share
construction checks between literal and projected lists, then centralize read checks for unreachable receivers. Compare
equivalent expressions in the generated tests, rebuild the guest, replay the evaluator checks and time the fast gate.

### Proposed refactor of Boolean and collection analysis

Keep Decision 13 and the current component interface. Use one parsed expression with one binding per reference. Derive
each operation’s types, outcomes and reads together. **Losing the position of an item must preserve what we know about
whether it exists. Losing the value of a result must preserve what we know about whether it can succeed.** Keep the work
inside `guests/computed/src/check` until the host checks in steps 5 and 6.

1. **Reproduce the discrepancies.** In `tests/equivalence.rs`, generate the finite cases in the investigation notes.
   Check the exact keys a selector requests, then compare the shipped evaluator’s value or error and actual reads with
   full and requested inputs. Cover an independent condition, repeated and negated conditions, a failed source, a failed
   predicate and a skipped body. Include a wrong type in a skipped branch and in a loop over an empty list. Keep the
   existing diagnostic locations.
2. **Fix Boolean composition first.** In `refine/facts.rs` and `refine/predicate.rs`, expose a typed view of the
   existing cases. A Boolean can succeed with true or false, fail, or have no execution path. A fallible case
   contributes both its value and a possible failure under its conditions. Keep type-only cases available to declaration
   checks. An unknown Boolean permits both successful values. A case with no successful value permits neither. Use the
   same rules for `&&` and `all`, and for `||` and `exists`. Keep the conditions attached to each result. A failed test
   selects neither arm. Require exact selector keys on all 80 operator chains before applying these rules to loops.
3. **Describe iteration once.** Replace the separate assumptions in `Case::iteration`, `concat` and `project_items`.
   Group alternatives by source item or map entry. A key with two possible names still describes one entry. Use Rust
   variants for required items, possible survivors and a range that can repeat zero or more times. Track order
   separately. Carry these groups in the existing facts through concatenation and projection. Derive positions and
   length from that same information. A known map has mandatory entries on success, without a guaranteed first key. Both
   `[node] + children` and `children + [node]` contain the node. Only the first guarantees its position.
4. **Apply each operation’s evaluation rules.** Check the body once in its binding scope. Reuse its facts per source
   group. Propagate source failures before starting the loop. Reuse `require_entry` for mandatory predicates and
   projected items. A rejected item skips the filtered body. Replace the `may_fail` shortcut in
   `Refinement::comprehension` with the following rules. Check all 120 finite selectors and the correlated cases.
   Preserve the existing checks for indexing, `only()`, `size()`, membership and duplicate keys.

   | Operation | Initial state | How to combine outcomes |
   | --- | --- | --- |
   | `all` | True | A false result decides the answer even after a recoverable predicate error. |
   | `exists` | False | A true result decides the answer even after a recoverable predicate error. |
   | `exists_one` | Zero matches | Count zero, one or at least two matches. A predicate error fails the expression even after two matches. |

5. **Keep the read policies explicit.** In `refine/reads.rs`, check direct references in every branch. At a computed
   lookup, record only keys that a compatible receiver and key can supply. Keep named references alongside whole-map
   requests for rename checks. Preserve reads made before failure and the evaluator’s separate record of actual reads. A
   rule must still report a failed property it read even if CEL recovers. Verify required formulas in
   `crates/ardent-eval/src/inherited.rs`, input encoding in `inputs.rs`, rename protection in `predicates.rs` and
   temporary project sync. Keep the direct skipped reference and genuinely dynamic selector blocked when `other` is
   optional.
6. **Bound the work and verify the release.** Reuse the existing pair budget. Combine equivalent outcomes at each step.
   For unknown lengths or excessive combinations, keep every possible type, read, success and failure, or report the
   existing limit. Never enumerate map permutations. Rebuild and package the guest. Verify that
   `crates/ardent-format/src/runtime/computed.wasm` matches the build. Replay the 88 TASK-66 cases and check the nested
   projections, 24 repeated projections and 80-key catalog against the current fuel limit. Verify fresh and repeated
   sync. Time `just check-fast` including compilation and keep it under ten minutes. Leave `just check` to the
   maintainer at finalization.

Strengthen the collection invariant. Distinguish positions after a variable prefix, keep empty bindings typed and
unreachable, share selection conditions between indexing and only(), then bound independent choices without losing
positions. Compare full and requested inputs and check the cause of the recurring defects.

Preserve element types through empty projections, share the successful choice for only() and index zero, pair
alternatives by position, then bound selection work across all candidates. Add regressions at each boundary, rebuild the
evaluator, verify requested reads and run the timed fast gate. Trace which collection facts the checker can still lose
and document the smallest way to protect them.

Reserve self as the owner of node-local properties. Update the view schema, local requirements, CEL lookups, edit and
rename paths, tests and docs together. Verify that inherited declarations remain distinct, a tag named self is rejected
and the timed fast gate passes. No migration or old alias.

Finish local lookup checks with skipped and executed branches and one compiled invariant across nodes. Then pass
existing and proposed property identities to edit guards, follow recorded draft reads through optional calculations, and
show the selected diagnostic in the Inspector. Exercise each path and rerun the timed fast gate.

Resolve draft reads to the node and row during input binding. Follow those identities across newly created children.
Defer failed view reads until CEL accesses them. Check the compilation budget with a full catalog. Show self.name in
diagnostics and remove unused arithmetic operator pairs. Rebuild the guest, run the timed fast gate and repeat the six
review checks.

For the receiver and read fixes, preserve each rule receiver’s native type, record dependencies when CEL consumes a
property map, defer provider errors until a read and show local names in rejected edits. Cover each case with
regressions and time the fast gate.

Remove hypothetical CEL execution from the guest and host. Base draft questions and prototype deferral on actual reads.
Test order independence, guarded inputs, fallback values and failed submissions. Rebuild the guest and run the timed
fast gate.

Compare integers and floating-point values exactly in CEL rules and formulas. Then defer preconditions only on an
executed read of an unanswered argument. Resolve absolute declaration names in the same catalog as ordinary names.
Verify each fix with regression tests and the rebuilt guest.

### Preserve typed action arguments

Use the values accepted by each editor and workspace action. Pass those values through typed invocations. Encode entity
identity once for CEL and use the same declaration lookup for scalar and list arguments. Keep unanswered inputs
separate. Verify tag assignment, other property types, discovery and publication, then time the fast gate.

Preserve pending property reads through CEL error recovery, bind action declarations independently of their targets,
then restore E from other panes after inline selection. Add regression tests, rebuild the evaluator and time the fast
gate.

Keep failed typed plugin reads visible to rules. Collect each failed effective value once for the Inspector and error
outline. Share shortcut availability with the message bar and place the red count on the right. Check draft safety,
custom keys and small terminals. Rebuild the guest and time the fast gate.

Compare named declarations by type and qualified name, including tag receivers in lists. Respect assigned Enter
shortcuts in the error outline and its hints. Limit row formatting to the pane height. Add regression tests, rebuild the
evaluator and time the fast gate.

Keep equality and list membership on named declarations independent of receiver values. Cover unrelated renames and
large notes, then align source pane hints with the error outline controls. Rebuild the guest and time the fast gate.

Preserve references while building and selecting list items. Use the CEL checker’s item types for lists that mix named
declaration kinds. Verify both input limits and renames, including genuine map and dynamic reads. Rebuild the guest,
replay the CLI cases and time the fast gate.

Resolve self keys on each supplied node and check the deletion boundary. Prototype lazy property reads with the existing
CEL guest and WebAssembly limits. Separate rename checks from data transfer, measure the prototype against the existing
corpus and remove redundant input analysis where the prototype proves equivalent. Recheck packaging and time the fast
gate.

#### Review follow-up on map ownership

1. Separate map key tests from list membership in rename checks. Keep explicit and dynamic property reads protected.
2. Share a map by node and map kind within one CEL evaluation. Keep child properties separate when their contents
   differ.
3. Reuse earlier lookups when CEL requests the full map. Preserve errors, draft reads and the combined input limit.
4. Index tag bindings once on the first read. Verify the four review cases, rebuild the guest and time the fast gate.

#### Let CEL request its environment

1. Remove custom CEL read analysis and its interface. Bind complete logical inputs from the receiver and use the CEL
   variable resolver to fetch expensive values on demand.
2. Use executed reads to schedule calculations and check actions with real arguments. Validate proposed renames normally
   and preserve authored expressions.
3. Replace analysis assertions with behavior tests. Update decision 13, the OpenSpec change and guides. Rebuild the
   guest, replay the CLI cases and time the fast gate.

For the current review, give CEL runtime access to individual node fields. Compare failed invariants using those reads.
Share node fields across collections and count nodes without loading field values. Check deferred stored values during
whole-map rule reads. Rebuild the guest and verify all three regressions under the existing limits.

For this review, separate key membership from value reads across the computed guest and host. Preserve pending, error
and draft information. Then validate stored values once per completed rule map. Test child renames, the input limit and
repeated size calls. Rebuild the guest and time the fast gate.

Keep each draft binding with its map entry and reuse both when completing a map. Check both lookup orders at the exact
input limit. Then record whole-map dependencies once per evaluation and verify repeated size checks during creation.
Rebuild the guest, rerun the CLI cases and time the fast gate.

Define each receiver contract once and enforce it when CEL calls a function. Give each deferred key one cached state.
Charge logical input once and meter all transfers as work. Exercise real map reads in different orders at the input
boundary, then rebuild the guest and verify the CLI and fast gate.

Keep entry IDs inside declaration resolution and expose only public names in property maps. Share the numeric operand
rules between checking and execution. Compare typed and indexed reads through the production adapter, including local
names, the input limit and the signed integer boundary. Rebuild the guest and verify the CLI and timed fast gate.

Reproduce the 24-map compilation limit with the Markdown project scope and reduce the work without raising the limit.
Align unary unsigned negation across declaration checking and execution and test its signed lower bound. Isolate the
optimized evaluator build, verify repeat builds reuse the artifact, compare packaged plugins and time the fast gate.

Keep private entry IDs out of property() calls while preserving checked host arguments, short names and self-qualified
names. Lead each CEL diagnostic with the cause so a multiline expression cannot hide it in the Inspector. Rebuild the
guest, check both regressions in the CLI and terminal and time the fast gate.

Keep the original calculation failure and its dependency path separate. Show the cause first in the Inspector. Keep the
error count visible in creation help and command menus. Reproduce both at 80×24 and time the fast gate.

Consolidate ownership after review. Document the invariant, add regression tests, resolve each creation offer once per
request, share declaration diagnostics, defer live choices to their callers, then remove redundant paths and time the
fast gate.

Review fixes in order
1. Add regressions for ancestor lists, named child inputs, terminal discovery and reference scans during rule checks.
2. Let the property resolver own typed, ordered list contributions for evaluation and creation approval.
3. Bind the parent defaults to the offer before resolving positional inputs and validating the preview scope.
4. Keep terminal action discovery independent of stored reference choices.
5. Check applicable preconditions before preparing inputs. Load external targets only for reference checks. Verify with
   the timed fast gate and CLI examples.

### Named creation and the proposed outline

1. Limit the format contract to construction inputs. Keep explicit assignments separate.
2. Scan proposed source before resolving stored declarations, defaults or owners.
3. Accept only unique, writable assignments on actual nodes for publication.
4. Use named flags for CLI and terminal creation and named bindings for hosted plans.
5. Remove positional conversion, predicted descendants and duplicate approval logic.
6. Verify preview, approval, sync, reopen and large outlines with the timed fast gate.

### Creation review fixes

1. Bind every approval to its tag view and every partial preview to the actual parent tags.
2. Use the existing writable declarations for stored assignments.
3. Separate named format inputs from stored flags and keep help handling before the child type.
4. Identify invalid values by node path and qualified property.
5. Keep partial commands editable through deferred validation.
6. Verify all seven cases with regressions, the timed fast gate and temporary CLI and terminal projects.

### Node identity and creation prompts

1. Compare nodes by evaluation and outline index while preserving each property view.
2. Test equality, list membership, unrelated errors, distinct siblings and deletion guards.
3. Share the flag name, owner and qualified property between CLI and terminal prompts. Test both interfaces.
4. Rebuild the evaluator, time the fast gate and repeat the two examples in temporary projects.

### Command bar completion

1. Identify the flag or value at the cursor and the exact text that Tab can replace.
2. Refresh choices when the cursor moves between a flag, its value and an insertion point.
3. Test both flag spellings, quoted values and duplicate prevention. Time the fast gate and repeat the terminal
   examples.

### Preserve omitted plugin inputs and quoted creation flags

1. Preserve optional inputs across the component boundary and keep compatible calls to existing plugins.
2. Remove positional binding reconstruction and test omission, explicit empty strings and supplied values.
3. Record assignment boundaries during tokenization and test completion on both sides of quoted assignments.
4. Verify packaged plugins, the command bar and approval with the timed fast gate.

### Escaped paths and creation approval

1. Share the flag separator rule across the CLI and command bar. Escape literal equals signs in node paths and preserve
   property values.
2. Show the resolved node path, qualified property and typed value from each prepared entry in both approval views.
3. Test both flag forms, completion, preview and publication. Check the docs and time the fast gate.

### Creation after node paths change

1. Trace how preview, staged actions and publication handle changes to node paths.
2. Share the rules that move anchors and project references.
3. Give one type ownership of the proposed outline, assignments and reference checks.
4. Use it to prepare creation and its stored values.
5. Remove duplicate relocation and checks.
6. Compare approved edits with the result after sync, including duplicate names, tag children and fixed choices.

Track the numbered positions used by each reviewed creation. Bind approval to the selected references, advance affected
revisions after each published plan step, then skip the second target map for unrestricted references. Test swaps,
cross-file plans and outside edits. Time the fast gate.

### Review of creation references

1. Keep the references selected during creation with the source revisions and numbered positions from the same review.
   Give the tag editor and hosted agent one reviewed draft to submit.
2. Check node creation against the selected sources, including the staged results of earlier approved actions. Test a
   move that leaves the child fingerprint unchanged.
3. Recheck project tag drafts under the write lock. Test changed targets, unchanged targets and edits to unrelated
   files. Time the fast gate and repeat both reported cases.

### Reference checks through publication

1. Retain the source revisions used to resolve each selected reference with the reviewed candidate.
2. Check those revisions just before publishing node and project tag writes. Test edits made after preparation.
3. Record the same revisions when hosted preview tools succeed. Test changed and unchanged proposals and earlier
   approved edits, then time the fast gate.

Capture project, tag and reference revisions at lookup. Require those observations on every prepared creation and verify
them under the source lock before publication. Rescan stale tag owners on demand. Test late mutations and unrelated
edits, then carry the same contract into TASK-69 and TASK-70.

Check that the current format still owns a file before using its cached outline. Carry precondition reads with the
creation proposal, check them at publication and refresh the clock before the first write. Exercise excluded files,
changed reference targets, independent edits and expiring windows.

Make creation authorization own the original parent, allowed child type, offer and observed targets. Under the source
lock, check the parent and proposed subtree with the same current tag snapshot and evaluate the rules on current view
data. Require the resulting authorization for publication. Test late ownership and stored view changes, including
independent edits and recovery.

Simplify the reviewed change. Build CEL declarations and qualified types in one catalog pass and keep action arguments
with their invocation. Borrow staged views during rule checks, check grants without rebuilding creation context, and
look up a single child without copying every rejection. Preserve disabled choices in inspection, rejection messages and
fresh checks before publication. Verify with the timed fast gate and strict spec validation.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Baseline from DOC-5 and the writer paths at 59f21314. The loader caught 30 of 38 errors. Optional edits could skip the
required-only traversal, and nested String rules could reach execution. Rename caught direct and indexed literal
comparisons but missed the split selector. The regression uses the same 88 rows, including four formulas read from
list-tags.json. Before changing WIT, I measured fresh compile calls through Python Wasmtime 51, with Markdown
headingLevel and datetime operations. I passed names and types for inherited, shadowed, local and argument fields as
extra strings through the old effects list to estimate transfer. For no extra fields, 12 fields, and 1,024 or 4,096
more, the extra payloads were 0, 289, 39,115 and 158,923 bytes. Median of 11 calls including instantiation was 1.94,
1.93, 7.16 and 34.50 ms, using 8.56, 8.57, 9.75 and 13.59 million fuel. Minimum working memory caps were 2,752, 2,752,
2,816 and 3,008 KiB. A bounded typed scope fits the existing 40 million fuel and 64 MiB limits. Cache compatible scopes
and retain the original schema for recovery.

The rebuilt component uses cel-core 0.5.1 for type checking and cel 0.16.1 for execution. The guest rejected 33 cases,
leaving 5 dependency errors for the host. Running the same Python Wasmtime 51 probe with typed WIT records used 0, 393,
47,411 and 191,795 estimated payload bytes. Median of 11 calls was 3.02, 7.32, 136.11 and 519.42 ms. Fuel was 8.58,
9.32, 9.87 and 11.46 million. Minimum memory caps were 2,816, 2,880, 2,944 and 3,072 KiB. These timings include Python
lowering nested records and concurrent builds. They do not measure Rust CLI latency. The plan shares repeated bindings
within a document. The engine rejects scopes larger than 1 MiB and retains the full checked scope for trap recovery.

The host ran all 88 TASK-66 cases. All 50 valid cases ran with empty and populated inputs, including the six expected
failures on empty input. Validation rejected 38 cases before execution. The guest workspace passed 246 tests and the
release packaging suite passed three. In a terminal, the Inspector showed an Integer error for issue.count and 7 for
issue.good. I corrected the formula to node.name.size(), synced and reopened First. Its count was 5 and good stayed 7. A
separate sync check preserved two invalid declarations, then removed each diagnostic as I repaired it. Changing a view
or format plugin introduced the expected error even without a receiver. A false invariant still exited 0 with a warning.
Both rename writers preserved authored bytes and the reopened rule rejected the protected edit.

Review fixes. A terminal test tried to rename @self:4k2m9qx7tb.state while a precondition read it. The Inspector named
the rule, preserved the view and still rejected the protected heading edit after reopening. Sync rejected the same two
invalid declarations before browsing, twice after browsing and after removing the verification record. An assignment
that changed a local input to String left the view unchanged. Sync also rejected a qualified String read for an Integer
result.

The guest now checks mixed lists and map keys. A leading blank line and two spaces put the diagnostic at line 2, column
3. The 88-case test runs the validator's programs with the bundled Markdown and datetime providers. The 50 valid cases
ran with both inputs, with six expected failures on empty input. The guest workspace passed 248 tests and the release
packaging suite passed three. The 4,096-field probe took a median of 408 ms during the concurrent checks across 11
calls, used 11.46 million fuel and fit in 3,072 KiB.

A debug sync of 1,000 Markdown headings with the same invariant took 0.92 s with one unrelated property and 0.99 s with
500. Before sharing each invariant's binding within a pass it took 1.12 s and 2.09 s. These local timings include sync
overhead.

The final `just check-fast` passed 1,416 Rust tests and the install recipe test. The browser theme test now replaces its
configuration atomically after two runs caught it reading an empty file during a rewrite. Both subsequent browser runs
passed all 48 tests. Strict OpenSpec validation passed all 21 items. The maintainer’s `just check` and archival in the
implementation PR remain open.

Second review. Adding a property to an assigned tag now checks existing local formulas. In the Inspector, adding String
score would have broken an Integer calculation. The edit left both files unchanged and sync passed. I repaired a saved
syntax error at line 2, column 7. After sync and reopening, the repaired value was 5 and an independent value remained
7.

The checker preserves unsigned and Range results and legacy scalar conversions. It checks literal map selections,
conditional operands and list concatenation. Number arithmetic keeps integer precision and rejects an inexact conversion
to floating point. The internal node index stays private to format functions.

The validator keeps one local program for reuse during requirement checks. With one local constant formula per heading,
peak memory for debug sync fell from 406 to 105 MiB on 160 headings. On 1,000 headings it used 107 MiB with the formula
and 104 MiB without it. The rebuilt guest checked 4,096 extra fields within 3,136 KiB and used 11.53 million fuel.

The corpus compares loading and editing for 38 rejections. For the 50 accepted declarations, it checks the expected
results or failures on both inputs. All 252 guest tests and three packaging tests passed. Strict OpenSpec validation
passed all 21 items.

After the second review, `just check-fast` passed 1,417 Rust tests and the installation test. The suite ignored 29
tests. The Rust rename browser test needed access to its temporary project through `/.vol`, so I ran the gate outside
the sandbox. The full `just check` remains open for the maintainer.

Third review. On 160 Markdown headings with one local constant formula each, the debug browser’s peak memory fell from
735 MiB to 181 MiB. Without formulas it used 178 MiB. On 1,000 headings it used 212 MiB with the formulas and 196 MiB
without them. Sync used 107 and 104 MiB respectively. The Inspector showed the expected value of 7 in both files.

The rebuilt CLI checked 23 declarations twice each. Sync rejected 15, accepted eight and preserved the configuration.
The Inspector rejected a conditional argument of the wrong type and kept the original values of 5 and 7 after reopening.
A parent read its child’s local calculation and produced 6 while a separate formula failed. Repairing that formula
cleared the error. Both operand orders produced the exact sum across the signed boundary and reported overflow above the
unsigned limit.

All 254 guest tests and three packaging tests passed. The 4,096-field scope used 11.54 million fuel and fit in 3,136
KiB. Strict OpenSpec validation passed all 21 items.

After all six fixes, `just check-fast` passed 1,419 Rust tests and the installation test. The suite ignored 29 tests.
The browser rename test needed access to its temporary project through `/.vol`. The maintainer’s full `just check`
remains open.

Fourth review. The rebuilt CLI checked 39 declarations twice each. It accepted 12 and rejected 27 without changing the
configuration. Adding and removing an unused Number property left dynamic arithmetic unchanged. The Inspector showed the
saved scalar union error alongside 7. I replaced the formula with node.name.size(), synced and reopened the project. The
two values were 5 and 7.

The checker now checks conditional selectors and mixed list operations in their original scope. A computed key could no
longer read the provider index. All three node size expressions returned 7 and the Markdown heading level remained 1.
The new sync cache signature changed once and stayed stable on the next run.

The validator releases guest instances and keeps checked inputs. For two Markdown headings and 160 unused tags with
constant formulas, peak debug sync memory fell from 413 MiB to 100 MiB. The same catalog without formulas used 93 MiB.
All 260 guest tests and three packaging tests passed. The 4,096-field measurement used 11.92 million fuel and 3,136 KiB.
Strict OpenSpec validation passed all 21 items.

After the fourth review, `just check-fast` passed 1,421 Rust tests and the installation test. The suite ignored 29
tests. I ran the gate outside the sandbox because the Rust rename test uses a temporary path under `/.vol`. The
maintainer’s full `just check` remains open.

Fifth review. Dynamic and direct Number reads agree with either operand order and with an unused branch. Mixed signed
and unsigned operations now check the result range. The Inspector returned the exact quotient, remainder and product at
9223372036854775808 and reported overflow for the next product.

The guest checks conditional selections and carries known list positions through joins, maps and filters that keep every
item. Tests combine these operations, reuse a variable name in nested scopes and check a chain of 12 conditional keys.
Sync rejects record constructors and reversed negative Range endpoints. The rebuilt CLI checked 81 cases twice, accepted
27, rejected 54 and preserved the configuration.

The tag catalog now prepares formulas as needed and releases temporary evaluators after their last receiver. On two
Markdown headings with 160 unused tags and one constant formula per tag, the debug browser peaked at 165 MiB, down from
577 MiB. Without formulas it used 164 MiB. Sync peaked at 101 and 93 MiB respectively.

All 265 guest tests, three packaging tests and 21 strict OpenSpec checks passed. The 4096-field probe used 11.92 million
fuel and 3136 KiB. The final `just check-fast` passed 1422 Rust tests and the installation test. It ignored 29 tests.
The browser rename test needs access to a temporary project under `/.vol`. The full `just check` remains open for the
maintainer.

Kept Decision 13. One pass now carries element types, literal keys and branch conditions through the computed guest. It
checks each comprehension body once and asks cel-core to check an operation again only when its inputs become more
specific. Numeric promotion uses those same types. Sync invalidates saved checks from the previous build.

The host rejected all 38 invalid declarations and ran the 50 valid ones on both inputs. In a separate comparison with
the previous guest, all 88 verdicts matched. The 47 cases that run without a provider also matched on values or errors
and actual reads. Three nested maps over six items each used 16.86 million fuel. The previous guest exhausted 40
million. A scope with 4,096 extra fields used 11.94 million.

The rebuilt CLI checked 20 focused declarations twice. It accepted 11, rejected nine and left the source and
configuration unchanged. All 268 guest tests, three packaging tests and 21 strict OpenSpec checks passed.

The final `just check-fast` passed 1,423 Rust tests and the installation test, with 29 tests ignored. The Rust rename
test needed its temporary path under `/.vol`, so I ran the gate outside the sandbox. Clippy passed on the computed
component alone. With dependencies included, Clippy rejected a generated binding with nine arguments. The maintainer’s
full `just check` remains open.

The adapter now keeps known alternatives and their conditions through filters, map projections, iteration and computed
selections. Required checks use the same results to detect formulas that always return null. Guards follow the variables
they read, including nested and shadowed names. Type tests narrow only the guarded branch. Ardent checks each possible
pair of literal Range endpoints.

Repeated operands share the same alternative. The rebuilt guest compiled the 100-item square example in 29.85 million of
40 million fuel units. Compatible formulas now share their bindings and the scope used to recover from a trap. In the
debug CLI with a warm cache, 600 distinct formulas on one tag peaked at 90.6 MiB, down from 251.8 MiB. One repeated
formula peaked at 90.3 MiB.

All 88 corpus verdicts and 47 provider-independent evaluations matched the earlier guest. The CLI checked 42
declarations twice without changing the sources or configuration. It rejected all eight required formulas that always
returned null. All 269 guest tests, three packaging tests, computed-component Clippy and 21 strict OpenSpec checks
passed.

The original fast gate passed 1,424 Rust tests and the installation test. Its CLI binary suite took 836 seconds.
AGENTS.md now requires timing each fast run and keeping it under ten minutes. The revised recipe leaves 88 agent plan,
29 edit and 24 project tag tests to the full gate. It retains all eight new CLI tests and representative approval,
recovery and rejected-write checks. With a warm build, just check-fast passed in 321.73 seconds, including 1,283 Rust
tests and the installation test. Three tests were ignored. The full gate remains with the maintainer.

The checker now keeps conditions shared by fields of one projected item and separates different items. It ties constant
branches to their matching inputs, detects required formulas that always return null, checks computed keys and narrows
filters with membership and disjunction. A guaranteed map entry determines the result of a successful lookup.

The guest matched the runtime on 13 review cases. All 30 tests of repeated operands compiled and ran within budget. The
100-item x * [x][0] expression used 30.69 million of 40 million fuel units to compile. The host shares qualified
declarations across owners while keeping local names separate. With a warm cache, the debug CLI synced 1,200 tags with
distinct formulas in 2.46 seconds at 99.5 MiB peak, down from 212 MiB. The cold start with ten tags peaked at 241.2 MiB.

The rebuilt CLI checked 63 declarations twice with stable diagnostics and unchanged inputs. It rejected 14 required
formulas that always return null and accepted the control. All 274 guest tests, three packaging tests, computed
component Clippy and 21 strict OpenSpec checks passed. The first fast run stopped at 352.89 seconds when a CLI test
encountered a busy project lock. The final run passed that test unchanged and finished in 358.38 seconds including
compilation. It passed 1,283 Rust tests and the installation test, with three ignored. No further tests moved to the
full gate.

The checker now keeps missing contributions and unsigned Integers reachable. Mixed Integer arithmetic works across the
signed boundary. Sync checks each scanner’s file formulas in its document scope. The checker preserves finite computed
keys, uses folded operands in predicates and keeps the order of known filter results.

The rebuilt guest used 30.0 million of 40 million fuel units for 100 nested list items. Reading the first or last 30 of
1,200 properties used about 35.2 million units. Both ends also passed with 4,096 properties. Checking a sum of 12
independent conditions inside children.all used 24.8 million units.

The CLI matched 64 expected results. All 280 guest tests, three packaging tests and 21 strict OpenSpec checks passed.
Clippy passed for the computed guest and for the computed and datetime WebAssembly targets. A separate all-target guest
lint flagged generated bindings and unused native datetime code.

The first fast run stopped after 195.91 seconds when the sandbox blocked the Rust rename test from creating a temporary
file. The unchanged test passed with filesystem access. The final just check-fast run took 418.96 seconds including
compilation. It passed 1,285 Rust tests and the installation test, with three ignored. No tests moved to the full gate.

File rules and computed properties now share the scanner’s document scope, including during rename checks. The guest
checks predicates, list positions and calculated keys from the same expression facts. Read collection uses the original
macro calls. Constant folding and execution share checked arithmetic. Verification revision 26 invalidates stale
results.

All 88 corpus cases passed through the host. The embedded guest passed 45 equivalence checks. All 43 CLI checks passed,
including repeated sync with either scanner order. A weighted sum of 12 conditions with a separate inner property lookup
used 24.02 million of the 40 million available fuel units.

The final just check-fast took 371.40 seconds including compilation. It passed 1,286 Rust tests and the installation
test with three existing tests ignored. No cases moved out of the fast gate. The guest workspace passed 283 tests,
packaging passed three tests and strict OpenSpec validation passed all 21 items. Clippy passed for the computed guest’s
native tests and WebAssembly target. The maintainer’s full check is pending.

The checker now compares resolved CEL types and tracks missing source ranges. Regression tests check that declared
dependencies cover actual reads. Wrapped receivers retain their origin through literal and calculated keys. The rename
checks protect both guarded reads and allow unrelated renames. Unknown arguments point to the original access.
Verification revision 27 invalidates older results.

List membership and Boolean filters fit the existing 40 million fuel limit. The 12-term membership test used 20.67
million units. The 100-item Boolean cases used at most 27.24 million.

The final just check-fast took 357.45 seconds including compilation. All 1,286 selected Rust tests and the installation
test passed, with three existing tests ignored. No tests moved to the full gate. The sandbox blocked a temporary file in
a Rust rename test on the first attempt. Both runs outside it passed. The guest workspace passed 285 tests, packaging
passed three, and Clippy passed for native and WebAssembly builds of the computed guest. All 33 focused CLI checks, the
88-case host corpus and all 21 strict OpenSpec checks passed. The maintainer’s full check remains pending.

The adapter now checks types and records reads from the same expression facts. It compares grouped conditions in their
lexical scope and preserves the receiver through selection, concatenation, map and filter. Presence tests on
arguments.property allow unrelated renames. Comparisons still protect the named property. Sync revision 28 invalidates
older checks.

Independent arithmetic choices keep up to 16 combinations before the adapter merges results by type. Range checks and
one-to-one projections keep exact alternatives. The 12-term index and map-size examples used 22.1 and 21.5 million of
the existing 40 million fuel units.

The rebuilt component passed 287 guest tests, three packaging tests and Clippy on native and WebAssembly targets. All 78
receiver checks matched execution. The rebuilt CLI gave the expected results in 66 sync checks. All 21 strict OpenSpec
checks passed.

The timed just check-fast passed in 434.42 seconds including compilation. All 1,286 selected Rust tests and the
installation test passed. Three existing tests were ignored. No cases moved to the full gate. The maintainer’s full just
check remains pending.

The adapter derives types and reads from the same parsed expression. Tests compare reported reads with execution. List
positions keep all their alternatives through an unknown suffix. Duplicate checks and lookups agree on signed and
unsigned map keys. Repeated presence tests share their guard. Counting a constructed collection and iterating argument
names no longer require the values. Sync revision 29 invalidates earlier results.

The checker bounds independent arithmetic before combining choices. Large property selectors retain possible declared
types and request the whole map. Range checks use endpoint bounds. The shipped component used 30.7 million fuel units
for two independent 100-item indexes, 22.9 million for a 12-term Range condition and 25.7 million for a 15-part selector
in a 1,200-property catalog. The limit remains 40 million.

Both timed just check-fast runs passed in 386.94 and 365.58 seconds including compilation. The final run passed 1,286
Rust tests and the installation test with three existing tests ignored. No tests moved out of the fast gate. All 291
guest tests, three packaging tests, native and WebAssembly Clippy checks, 99 CLI sync cases and 21 strict OpenSpec
checks passed. The evaluator agreed with the checker on 112 value and read cases and 78 receiver projections. The full
just check remains with the maintainer.

The adapter now defines each operation once on facts attached to the parsed CEL tree. A failed selection retains its
checked type on that branch. Key lookup, collection reads, bounds and Range checks reuse the same facts. Independent
loops can combine scalar alternatives after the checker matches correlated positions. Sync revision 30 invalidates
earlier checks.

The shipped guest agreed on values and errors with complete and requested inputs in 96 short-circuit cases and 72
receiver projections. The original warning appeared for both node and entity on first sync and replay. Comparing two
100-item indexes used 30.5 million fuel units or less. Early, late and missing keys in a 4,096-property catalog used
less than 30 million of the existing 40 million units.

The final timed just check-fast passed in 380.59 seconds including compilation. All 1,287 selected Rust tests and the
installation test passed. Three existing tests were ignored. No tests moved to the full gate. The guest workspace passed
295 tests. Three packaging tests, native and WebAssembly Clippy for the computed guest, and all 21 strict OpenSpec
checks passed. The full just check remains with the maintainer.

The checker now keeps reads and property selectors when CEL can recover from a failed Boolean operand. It validates map
keys at construction and uses the evaluator’s conversions, key types and bounds at lookup. Matching shared conditions
before comparing values reduced the six-condition case from an exhausted 40 million fuel units to 25.8 million. Sync
revision 31 invalidates earlier verification records.

The shipped evaluator matched complete and requested inputs in 264 cases. The CLI passed 34 sync checks, including
repeat runs. All 295 guest tests, three packaging tests, 21 strict OpenSpec checks and native and WebAssembly Clippy
checks for the evaluator itself passed.

The sandbox blocked a temporary write in a Rust rename test after 136.81 seconds. The complete just check-fast retry
passed in 405.39 seconds, including compilation. It passed 1,287 Rust tests and the installation test, with three
existing tests ignored. The fast gate kept all existing tests. The maintainer’s full just check remains pending.

The adapter now assumes operations can fail until it proves success. Failed method calls retain fallback reads and
action selectors. Map validation and selection share key compatibility checks, including unsigned Integer inputs.
Literals, arithmetic and conversions use CEL values. Verification revision 32 invalidates earlier results.

The rebuilt evaluator agreed on complete and requested inputs in 456 comparisons. It passed the 88-case corpus and 20
additional checks. All 24 CLI sync checks passed, including repeated runs. A blocked rename left the configuration,
source and both view files unchanged. All 298 guest tests, three packaging tests, 21 strict OpenSpec checks and native
and WebAssembly Clippy checks for the computed component passed.

The timed just check-fast passed in 376.81 seconds including compilation. It passed 1,287 Rust tests and the
installation test, with three existing subprocess entry points ignored. No tests were removed. The maintainer’s full
just check remains pending.

The evaluator rejects optional selectors and optional list and map entries before using partial reads. A saved optional
formula with invalid syntax still opens for repair. Map checks catch constant branches and repeated field expressions.
Filters use the types CEL receives. Dot and constant index selections share a condition on the same receiver and
binding. Verification revision 33 invalidates earlier results.

A membership test with two 100-item lists used 31.4 million fuel units for matches and 32.7 million for misses under the
40 million limit. When the comparison budget runs out, analysis keeps both outcomes and may request an extra property. A
separate map with 80 distinct computed keys exhausted the limit in both the control and the rebuilt component.

Complete and requested inputs agreed in 494 comparisons. The 88-case corpus, 20 controls, 44 CLI sync runs, 301 guest
tests, three packaging tests and 21 strict OpenSpec checks passed. Native and WebAssembly Clippy checks for the computed
component passed. The embedded component and all 11 packaged files matched fresh builds.

The timed just check-fast passed in 370.22 seconds including compilation. All 1,287 selected Rust tests and the
installation test passed. Three existing subprocess entry points stayed ignored. No tests were removed. The maintainer’s
full just check remains pending.

The adapter now resolves each reference once. An absolute name such as `.node` keeps its global type inside loops. Node
rules compare `node` and `entity` as the same receiver and keep local bindings distinct. Both rename writers preserve
the original files and action rule when a loop shadows `node`.

Map validation checks compatible branches with CEL numeric key equality. It sorts computed keys with the same comparison
used for conditions. Revision 34 invalidates prior verification results. Extra Number overloads apply only in scopes
that declare Number. All 144 dynamic arithmetic and comparison cases agreed with and without an unrelated Number
property.

Both operand orders fit the 40 million fuel limit for 74 computed keys with a Number property and 80 keys without one.
The 80-key case with a Number property still exhausts the limit. The limit stayed unchanged.

Complete and requested inputs agreed in 590 comparisons. The 88-case corpus, 20 controls, 70 conditional maps across
four inputs each, 80 CLI sync runs, 302 guest tests, three packaging tests and 21 strict OpenSpec checks passed. Native
and WebAssembly Clippy checks for the computed component passed. The embedded component and all 11 packaged files
matched fresh builds.

The timed `just check-fast` passed in 384.81 seconds including compilation. All 1,287 selected Rust tests and the
installation test passed. Three existing subprocess entry points stayed ignored. No tests were removed. The maintainer’s
full `just check` remains pending.

The checker resolves absolute function calls against the registered signatures. Catalog edits now defer an absolute node
read whenever they would defer the same unqualified read. Equivalent comprehensions share a condition even when the
local names differ. Captures retain their original bindings.

Conditions and map keys now use the same expression identity. Duplicate checks include repeated computed lookups and
conditional branches that select the same fields. The checker drops a field’s identity when a Boolean operation can
change its value or another iteration can supply a different value. Revision 35 invalidates cached checks.

Both operand orders for 80 computed keys fit the unchanged 40 million fuel limit with an unrelated Integer or Number
declaration. In the CLI sample, both catalogs passed through 82 keys with the field first and 80 with the constant
first. The next size reached the limit in both catalogs.

All 590 comparisons of complete and requested inputs agreed. The 88-case corpus, 20 controls, 170 conditional maps with
four inputs each, 144 dynamic operator comparisons and 105 CLI sync runs gave the expected results. All 304 guest tests
and three packaging tests passed. Native and WebAssembly Clippy checks for the computed guest passed. The embedded
component and all 11 packaged files matched fresh builds. All 21 strict OpenSpec checks passed.

The timed `just check-fast` passed in 379.72 seconds including compilation. All 1,288 selected Rust tests and the
installation test passed. Three existing subprocess entry points stayed ignored. No additional exclusions were needed.
The maintainer’s full `just check` remains pending.

The adapter now reuses a resolved fact until an operation invalidates it. Both `type()` and `.type()` use the same
runtime handler for missing, supplied and unknown values. Conditions and map keys keep the identity of a selected
Boolean through indexing, `only()`, projections and negation. A loop drops identities that depend on the current item
and keeps captured values. Boolean tests over maps preserve identity unless a nested operation depends on key order.
Revision 36 invalidates earlier cached checks.

A list index no longer enables unrelated Number operators. When a computed field name reveals a Number, the checker
consults the extra signatures for that operation. The 74-key sample with a computed list index used about 38.87 million
fuel units in both catalogs. In the CLI sample both passed through 76 keys and reached the unchanged 40 million limit at
77. The 80-key maps without the index still passed in both operand orders.

All 598 comparisons of complete and requested inputs agreed. All 84 comparisons of direct and computed Number selectors,
144 dynamic operator comparisons and 116 CLI sync runs gave the expected results. The 88-case corpus and 20 controls
passed. All 305 guest tests and three packaging tests passed. Native and WebAssembly Clippy checks for the computed
guest passed. The embedded component and all 11 packaged files matched fresh builds. All 21 strict OpenSpec checks
passed.

The timed `just check-fast` passed in 375.74 seconds including compilation. All 1,288 selected Rust tests and the
installation test passed. Three subprocess entry points stayed ignored. No additional exclusions were needed. The
maintainer’s full `just check` remains pending.

A resolved fact supersedes every earlier approximation of that fact. The host now uses one type mapping for checking and
execution. Dyn and Value store scalars, and Node stores text. Once every compatible operand combination passes, the
adapter discards only the earlier overload error for that operation. Fields keep their receiver through selections and
projections. Positions distinguish different children. Revision 37 invalidates older cached checks.

Only a resolved Number operand can trigger an extra signature lookup. The 74-key sample with a computed property name
used about 38.97 million fuel units in both catalogs. Both CLI runs accepted 76 keys and reached the unchanged limit at
77. The 80-key maps without the lookup passed in both operand orders and both key orders, using at most 39.83 million of
40 million units.

All 670 comparisons of complete and requested inputs agreed. All 72 duplicate-key controls, 160 comparisons of direct
and computed Number selectors and 144 CLI sync runs gave the expected results. All 308 guest tests, three packaging
tests and 21 strict OpenSpec checks passed. Native and WebAssembly Clippy checks for the computed guest passed. The
embedded component and all 11 packaged files matched fresh builds.

The timed `just check-fast` passed in 421.61 seconds including compilation. All 1,289 selected Rust tests and the
installation test passed. Three subprocess entry points stayed ignored. No additional exclusions were needed. The
maintainer’s full `just check` remains pending.

List addition now keeps the result type with its items. The checker clears only the earlier overload or Boolean mismatch
for the expression it resolved. A child or descendant keeps its position through constant indices and one-to-one
projections. Filters that can drop items break that correspondence. Function diagnostics point to the call. Revision 38
invalidates older cached checks.

With count present, the invariant that missed it now returns false with both complete and requested inputs. Rename
validation protects the property selected by the precondition. All 594 comparisons of equivalent selections agreed,
including the 48 that failed in review. All 670 comparisons of complete and requested inputs agreed. All 168 CLI sync
runs gave the expected results and preserved the source and configuration.

All 312 guest tests, three packaging tests and 21 strict OpenSpec checks passed. Native and WebAssembly Clippy checks
for the computed guest passed. The embedded component and all 11 packaged files matched fresh builds. The 80-key sample
used up to about 39.87 million of 40 million fuel units. With an additional computed property lookup, the CLI sample
passed at 76 keys and reached the limit at 77.

The timed `just check-fast` passed in 379.38 seconds including compilation. All 1,289 selected Rust tests and the
installation test passed. Three subprocess entry points stayed ignored. No additional exclusions were needed. The
maintainer’s full `just check` remains pending.

A filter can move a later child or descendant to the front of a list. The checker now keeps the known leading items and
drops the position of a surviving item when the filter can shift it. The CLI blocked deletion at preview and execution
without changing the source or configuration. The same read blocks a property rename.

The checker retires an earlier undefined field error only after checking the selected receivers, including those in
`has()`. It checks mixed map indexes against the resolved key types and still permits missing keys of a compatible type.
When the host rejects an action call or an invariant input, loading and editing report the same line and column from the
parsed formula.

All 168 filtered list comparisons agreed with complete and requested inputs. The 88-case corpus, 20 controls, 594
selector checks, 314 guest tests and three packaging tests passed. The embedded component and all 11 packaged files
matched fresh builds. Native and WebAssembly Clippy checks for the computed guest and all 21 strict OpenSpec checks
passed.

Both operand orders passed for the 80-key map samples. With 81 keys, `node.name + 'k0'` through `node.name + 'k80'`
passed. Reversing the operands reached the existing 40 million fuel limit and sync reported the error on the property.

The timed `just check-fast` passed in 467.12 seconds including compilation. All 1,291 selected Rust tests and the
installation test passed. Three subprocess entry points stayed ignored. No additional exclusions were needed. The
maintainer’s full `just check` remains pending.

The adapter now compares resolved values and operations inside larger expressions and keeps the original syntax for
diagnostics. It rejects unsupported `cel.bind` even in skipped branches. Type names no longer count as external inputs.
Selections preserve the identity of the selected value, and equivalent call and presence forms agree in conditions and
map keys. Loading and editing a rule report the same location for constant evaluation failures, at the start of the
checked expression. Sync rechecks earlier results with cache revision 40.

All 318 guest tests and three packaging tests passed. The rebuilt evaluator agreed on complete and requested inputs in
240 focused comparisons and rejected all 30 duplicate keys. The CLI passed 26 declaration checks and 19 action checks.
Blocked deletions preserved the source and configuration.

Both operand orders fit the existing WebAssembly budget with 81 keys and reached the limit with 82. In a separate
formula that also read a property, 76 fit and 77 reached the limit. The budget applies to the whole expression.

The timed `just check-fast` passed in 409.50 seconds including compilation. All 1,292 selected Rust tests and the
installation test passed. Three subprocess entry points stayed ignored. No additional exclusions were needed. The
maintainer’s full `just check` remains pending.

Resolved values keep their identity and dependencies across scopes, branches and selection. Invariants and preconditions
report a failed calculation when they iterate over its property map, check its size or compare it with another map.
Independent computed properties can still enumerate the available keys.

The checker uses the declaring scope’s bindings to compare aliases and keeps both spellings for rename checks. It
preserves values shared by reachable branches and compares a projection at a known position using its original loop
body. A filter or a variable index can change the selected item. Sync rechecks saved results with cache revision 41.

All 321 guest tests, three packaging tests and 21 strict OpenSpec checks passed. The rebuilt evaluator agreed with
complete and requested inputs in 384 comparisons and rejected all 48 duplicate keys. The CLI passed 69 checks, including
blocked deletions that preserved the source and configuration. Both 81-key samples fit the existing WebAssembly budget.
Both 82-key samples reached the limit.

The timed `just check-fast` passed in 412.74 seconds including compilation. All 1,294 selected Rust tests and the
installation test passed. Three subprocess entry points stayed ignored. No additional exclusions were needed. The
maintainer’s full `just check` remains pending.

The checker now carries a resolved value and its binding dependencies together. Guards and map keys use the same Rust
type. Selecting an item updates its position through nested projections and list concatenation. Conditional receivers
keep a shared identity, while filters and changing indices can still select different items. After 64 dependencies the
checker compares the current expression and its bindings to bound repeated projections.

Invariants and preconditions report a failed property read even if another operand determines the Boolean result. A
skipped branch still performs no read. Sync rechecks saved results with cache revision 42.

All 323 guest tests and three packaging tests passed. Native and WebAssembly Clippy passed. All 11 packaged files and
the embedded evaluator matched the rebuild. The shipped evaluator agreed on complete and requested inputs in 480
comparisons and 288 checks of failed reads and skipped branches. It rejected 60 duplicate keys. Another 624 projection
checks found no missing reads. All 86 CLI checks passed, including blocked deletions that preserved the source and
configuration. Both 81-key samples passed and both 82-key samples reached the existing CLI limit.

The timed `just check-fast` passed in 390.97 seconds including compilation. All 1,294 selected Rust tests and the
installation test passed. Three subprocess entry points stayed ignored. No additional exclusions were needed. All 21
strict OpenSpec checks passed. The maintainer’s full `just check` remains pending.

The shared CEL interface now fixes guards, invariants and preconditions to Boolean. Only preconditions carry action
arguments. Binding a property keeps the program in its formula or template guard and preserves the authored text.
`FormulaOrigin` distinguishes typed property inputs from the display text used by legacy computed expressions.

A pending read carries its property key from the guest to the scheduler. A failure whose message begins with “Pending
property” stays a failure. The evaluation cache uses `thiserror` to retain the original runtime or CEL error across
repeated lookups.

All 324 guest tests and three packaging tests passed. Native and WebAssembly Clippy passed for the computed guest. All
11 packaged files and the embedded evaluator matched the rebuild. The shipped component agreed on complete and requested
inputs in 480 comparisons and passed 288 checks of failed reads and skipped branches. All 86 CLI checks passed. A
separate CLI check confirmed that identical expression text can read different input types in a property formula and a
legacy calculation. Reversing the rule produced the expected warning on all three headings.

The timed `just check-fast` passed in 494.95 seconds and again in 452.61 seconds after the last change, including
compilation. All 1,296 selected Rust tests and the installation test passed. Three subprocess entry points stayed
ignored. No additional exclusions were needed. All 21 strict OpenSpec checks passed. The maintainer’s full `just check`
remains pending.

Selection now keeps the identity of a list. Boolean operations preserve a value when the result cannot change it.
Equality comparisons use the same operands in either order, even after selecting a child. Conditions and map keys share
these results. Invalid uses of `union(this)` retain their original location. Cache eviction and evaluation now use the
same declaration scope for invariant programs.

All 327 guest tests and three packaging tests passed. Native and WebAssembly Clippy passed for the computed guest with
`--no-deps`. Including the generated bindings also reported a nine-argument function in the generated code. The rebuilt
evaluator and all 11 package files matched the shipped copies.

The shipped evaluator agreed on complete and requested inputs in 864 comparisons, including failed and skipped reads. No
read was missing in 4,800 collection cases or 516 conditional lookups. Sync and preview rejected guaranteed duplicate
keys and accepted valid branches. All 21 strict OpenSpec checks passed.

The sandbox blocked a temporary file in a Rust rename browser test after 139.41 seconds. With filesystem access,
`just check-fast` passed in 367.33 seconds including compilation. All 1,297 selected Rust tests and the installation
test passed. Three subprocess entry points stayed ignored. No tests were removed. The maintainer’s full `just check`
remains pending.

The CEL checker now tracks Boolean conditions, list lengths, item positions and possible failures independently on the
same parsed tree. It uses resolved `cel-core` names for provider calls when available. It keeps Ardent bindings for
scoped names. The bounded analysis covers the reported cases without an additional runtime dependency.

Added `proptest` as a development dependency to generate and shrink Boolean selector cases. Four of the five new test
groups failed before the change. All five now pass. Both gates run the computed guest tests with a fixed seed. All 332
guest workspace tests and three packaging tests passed. Native and WebAssembly Clippy passed for the computed guest with
`--no-deps`. The rebuilt guest matches the embedded bytes and the other release packages match `plugins/`.

The shipped evaluator returned the same values and errors with complete and requested inputs in 2,160 comparisons. It
caught all 14 guaranteed duplicate keys and accepted all 12 distinct controls. The 88-case comparison showed no change
and the compilation fuel boundary stayed the same. CLI sync rejected five guaranteed duplicates and accepted five
distinct or valid formulas without changing the source or configuration.

`just check-fast` passed in 382.19 seconds including compilation. All 1,409 selected Rust tests and the installation
test passed, with three subprocess entry points ignored. No tests were removed. All 21 strict OpenSpec checks passed.
The maintainer’s full `just check` remains pending.

The CEL invariant now covers the conditions for failure as well as success. The checker distinguishes a value, a
failure, either outcome and an unreachable branch. A decisive Boolean operand can determine the result on its own. A
failed index cannot supply a property name. Conditional expressions and map selections use the same test for a Boolean
value under a known condition. Membership in a list containing a single literal and equality protect the same property
during a rename.

Four regression groups failed before the fixes. A further regression caught an unnecessary whole-map read on a failed
lookup. The generated test now compares values, read sets and errors on complete and requested inputs. All 336 guest
workspace tests and three packaging tests passed. Native and WebAssembly Clippy passed for the computed guest with
`--no-deps`. The release component matched the embedded bytes. The other release packages matched `plugins/`.

The 88-case replay and the compilation budget boundary were unchanged. All 2,160 input comparisons and 4,608 additional
short-circuit comparisons agreed. The latter included 2,112 errors. In temporary projects, sync accepted all eight valid
rule and property cases, rejected all four wrong result types and accepted the equivalent Boolean lookup and rejected
the duplicate key.

`just check-fast` passed in 397.80 seconds including compilation. All 1,413 selected Rust tests and the installation
test passed, with three subprocess entry points ignored. No tests were removed. All 21 strict OpenSpec checks passed.
The maintainer’s full `just check` remains pending.

The checker now tracks the conditions for a failed lookup separately from those for a successful lookup. A failed
operand contributes no value to the next operation. When `&&` or `||` recovers from a failed list index, `only()`, map
index or field selection, the checker keeps every property name the result can select. A lookup that can never succeed
contributes no property name. The checker still verifies the types of ambiguous list items.

Two regression groups failed before the fix. The generated test now varies the lookup independently of the Boolean
operator and checks every actual read against the requested keys. All four preconditions returned `false` with both
complete and requested inputs. CLI sync accepted all four required formulas, rejected each invalid Integer formula and
reported the same rule violations as the control. The source and configuration stayed unchanged.

The 88-case replay and the compilation budget boundary were unchanged. All 6,768 input comparisons and 80 additional
recovery cases agreed. All 338 guest workspace tests and three packaging tests passed. Native and WebAssembly Clippy
passed for the computed guest with `--no-deps`. The rebuilt evaluator matched the embedded component and the other
packages matched `plugins/`.

`just check-fast` passed in 407.99 seconds including compilation. All 1,417 selected Rust tests and the installation
test passed, with three subprocess entry points ignored. No tests were removed. All 21 strict OpenSpec checks passed.
The maintainer’s full `just check` remains pending.

A failed expression keeps its static type for validation. A failed condition selects neither branch. List items, map
keys and map values must all succeed before a lookup can select a property name. The checker carries failures separately
and keeps the conditions shared by successful choices. It uses the same parsed tree and the existing case types.

Four regression groups failed before the fixes. Generated tests now compare complete and requested inputs for
conditional selectors and collections, including Boolean recovery. All 341 guest workspace tests and three packaging
tests passed. Native and WebAssembly Clippy passed for the computed guest with `--no-deps`. The rebuilt evaluator
matched the embedded component. The other packages matched `plugins/`.

The 88-case replay and the compilation budget boundary were unchanged. All 10,880 input comparisons agreed, including
432 cases that checked which properties a list or map could select. In temporary projects, sync rejected 11 wrong result
types and accepted three correctly typed controls. It accepted 18 valid dependency cases and rejected three that read an
optional property. The source and configuration files stayed unchanged.

The first `just check-fast` run stopped after 109.78 seconds when `rust_lsp_rename_across_files` timed out at the
command prompt. The same test passed on a complete rerun. The gate passed in 371.42 seconds including compilation. All
1,420 selected Rust tests and the installation test passed, with three subprocess entry points ignored. No tests were
removed. All 21 strict OpenSpec checks passed. The maintainer’s full `just check` remains pending.

The checker now validates both conditional branches even when a lookup can return only one Boolean value or fail.
Literal lists and projections share the same construction checks. A filter with an uncertain result still has to
evaluate each required item. Unreachable receivers request no properties through `has`, `in` or `size`.

All three regressions failed before the fixes. The 345 guest tests, three packaging tests and computed guest Clippy
checks for native and WebAssembly targets passed. The release guest matches the embedded evaluator and the rebuilt
packages match `plugins/`. The 88-case replay and the compilation budget boundaries stayed unchanged. Complete and
requested inputs agreed in 17,462 comparisons.

In temporary projects, `ardent sync` rejected 29 invalid result types and accepted 12 correctly typed controls. It
accepted 34 valid dependencies and rejected nine cases that needed an optional property or the whole map. The source and
configuration files stayed unchanged.

`just check-fast` passed in 432.15 seconds including compilation. All 1,424 selected Rust tests and the installation
test passed. The three ignored entries run as subprocesses. No tests were removed. All 21 strict OpenSpec checks passed.
The maintainer’s full `just check` remains pending.

### Investigation of Boolean and collection analysis

I tested the embedded evaluator and the current CLI before changing the checker. For each list of zero to three items
drawn from `0`, `1` and `2`, I used `x == 1 ? true : (x == 0 ? false : [true][1])` inside `all`, `exists` and
`exists_one`. Each result selected `node.properties[test ? 'count' : 'other']`. The checker requested both keys in all
120 cases. Execution selected only `count` in 35, only `other` in 38 and neither in 47. Full and requested inputs agreed
in every case. Comparing the results alone misses these extra dependencies.

A small model of the three operations matched execution in those 120 cases and 132 trials with repeated, negated or
independent conditions. The checker requested extra keys for 26 of the 33 expressions in the latter group. Of 80
corresponding `&&` and `||` chains starting from true and false respectively, eight requested a key after an unrecovered
error. For example, `[true][1] && true` cannot select a key. The pinned evaluator defers ordinary predicate errors in
`all` and `exists`. Fatal errors and a failure to construct the source cannot be recovered by a later item.

I also tried 18 collection expressions with two values of `node.in_section` and either zero or two children. When a
projected body failed for one value of the condition, the checker correctly ruled out that value for
`[node] + children`. It lost that fact for `children + [node]` and for a one-entry map. Both guarantee an iteration on
successful construction. An empty map or `children` alone can skip the body.

Sixteen temporary sync cases confirmed the user impact and controls. With `count` required and `other` optional, sync
accepts the selector with `[1].map(x,x==1).only()` and rejects it with `[1].all(x,x==1)`. Both read only `count`. The
existing declaration policy deliberately checks the direct reference in `true ? 4 : node.properties.other`. Preserve
that distinction. No change to CEL, the host interface or the declaration policy is proposed.

### Boolean results and collection iteration

Logical operators and collection predicates now share the rules for combining Boolean results. Each success and error
keeps its own conditions. A collection groups the alternatives for each entry and tracks order separately. A filter
carries the conditions under which it skipped each item. A required item after an unknown number of children stays
required. When `only()` can return just that item, other candidates still supply their types for declaration checks.
Decision 13 and the component interface are unchanged.

The embedded evaluator requested exactly the observed property names for all 120 finite predicates, 80 Boolean chains
and 33 expressions over 132 combinations of conditions. Another 1,260 comparisons covered filters, projections, errors
and repeated conditions. Full and requested inputs agreed, and no selector requested extra keys in those checks. All 18
collection cases matched with zero or two children. In temporary projects, first and repeated sync accepted 12 valid
cases and rejected four controls. Source and configuration files stayed unchanged.

Bounding the number of conditions per outcome kept the 100-item `exists_one` case under 38 million of the 40 million
fuel units. The host passed the 88-case corpus and the existing compilation budget checks. The embedded component and
all five plugin packages match the release build. All three packaging tests passed.

The sandbox blocked a temporary directory in a Rust rename test. A later terminal initialization test exited without
diagnostics and passed unchanged on the next run. The final `just check-fast` passed outside the sandbox in 408.81
seconds including compilation. All 1,428 selected Rust tests and the installation test passed. The three ignored entries
run as subprocesses. No tests were removed. The maintainer’s full `just check` remains pending.

The collection checker used to reconstruct positions from lengths and treat item positions as ordinary Boolean choices.
This let a filter lose its skip conditions and let a work limit merge unrelated positions. An unresolved index also lost
the binding that chose it. The shared lookup now keeps bounds and binding dependencies together. Indexing and only() use
the same surviving items. Empty iterations supply a type without creating a runtime value. The checker groups
alternatives by position before combining them.

The packaged evaluator agreed with complete and requested inputs in 1,092 comparisons. These covered 480 filter cases,
124 child selections, 252 projection checks, 128 nested selections and 108 independent filter cases. Initial and
repeated sync gave the expected results for 48 cases without changing source or configuration. The 100-item exists_one
case used 38.37 million of 40 million compilation fuel units.

The final just check-fast passed in 441.22 seconds including compilation. All 1,432 selected Rust tests and the
installation test passed. The three ignored entries run as subprocesses. No tests were removed. All 21 OpenSpec checks
passed. The maintainer’s full just check remains pending.

The checker treated positions in the same loop and choices in independent loops alike. It also reapplied the left
condition when combining Boolean outcomes. Keep element types on empty lists, share the successful selection for only()
and index zero, pair outcomes by loop position, and bound the whole product for independent loops. Skip filter
combinations for an unrestricted index. Keep Decision 13 and the existing fuel limit.

The packaged evaluator gave the same values, errors and reads with full and requested inputs in 1,197 comparisons. All
132 sync runs gave the expected results without changing the source or configuration. The six optional entries followed
by 60 fixed items took about 20.5 million compilation units. A nested 100-item conditional with 256 extra properties
used about 39.2 million of 40 million. All five plugin packages matched the build.

The timed fast gate caught a regression in the three-loop sync case and the new 100-item conditional exceeded the
budget. The checker now distinguishes independent loops and reuses branch outcomes. After both fixes, just check-fast
passed in 402.30 seconds including compilation. All 1,433 selected Rust tests and the installation test passed. The
three ignored entries serve as subprocesses. No tests were removed. All 21 OpenSpec checks passed. The maintainer’s full
just check remains pending.

### Runtime evaluation and native CEL declarations

Replaced predictive analysis with scoped declarations, conservative input requests and actual reads. The shipped guest
supplies native Property, Tag, Action and Node structs. A failed formula leaves the entity and authored input available
for repair. F8 lists detected failures in the open document. Node creation and bulk edits wait for the inputs read by
each calculation. The examples needed no syntax changes.

All 88 TASK-66 cases ran through load and edit. The checker rejected 31. The guest ran the other 57 on two inputs each.
The OpenSpec design records the phase changes and measurements for 1,205 declarations. Rebuilt the computed guest and
verified the release packages against a fresh build.

The timed `just check-fast` passed in 360.55 seconds including compilation. 1,356 selected Rust tests and the
installation recipe passed. Two Rust rename browser tests timed out on the prior run and passed unchanged on the rerun.
The maintainer's full gate and OpenSpec archive remain pending after review.

### Show errors in the outline

Replaced the F8 list with an error outline on `E`. It groups invalid properties and failed invariants under each
affected node in the open document. The source follows the selection. Enter or `p` opens the selected property in the
Inspector. Returning with `E` or Esc preserves the ordinary outline's folds and selection. Existing personal bindings
take precedence over the new default.

The final timed `just check-fast` passed in 321.02 seconds including compilation. All 1,358 selected Rust tests and the
installation recipe passed. Strict OpenSpec validation passed all 21 items.

### Bind local properties when a formula runs

Reserved `self` for a node's own properties. Stored fields, requirements and formulas use `self.priority`. The examples
needed no changes. A lookup in a skipped branch causes no error. A missing local declaration fails when the lookup runs
on that node. In a 100-node Markdown project with local properties and one shared invariant, peak memory for sync fell
from 326 MiB to 141 MiB. The same project used 127 MiB without the invariant.

Edit checks receive the selected declaration and formula text or the proposed new property. Draft creation follows
actual reads through optional calculations. The Inspector shows the selected property's error above the fields. I
verified formula repair, property addition, short-circuiting and draft creation in temporary projects. In an 18-node
example I opened the final error after earlier failures filled the message bar.

The timed `just check-fast` passed in 406.40 seconds including compilation. All 1,361 selected Rust tests and the
installation recipe passed. The fast gate needed no exclusions. Strict OpenSpec validation passed all 21 items. The
maintainer's full gate and archive remain pending.

Drafts now follow the node and property row that CEL read. A short name supplied by another tag and a parent reading its
first child's priority both wait for the right answer. A skipped view lookup leaves the formula valid. Reading the
failed view, testing its membership, counting views or iterating over them reports the error.

The checker resolves qualified names on demand from the same sorted catalog as runtime lookups. Both ends of
1,200-property tags passed 30-term sums under the existing fuel limit. Verified direct and dynamic declaration lookups.
Sync, the error outline and the Inspector show `self.priority`. Repairing the local formula cleared both its warning and
the dependent warning. Removed the unused arithmetic operator pairs and rebuilt the computed guest.

The final timed `just check-fast` passed in 364.31 seconds including compilation. All 1,364 selected Rust tests and the
install recipe passed. No exclusions were needed. The maintainer's full gate and archive remain pending after review.

Rules now receive a native tag or node with its effective properties. Draft checks record unanswered fields when CEL
consumes the property map and exclude the current calculation. Source and tag view errors reach only affected reads.
Rejected writes and renames show local names such as `self.priority`.

In temporary projects, one shared invariant identified the tag and node independently. A heading preview using `exists`
asked only for `review.first`, then saved and synced after the answer. With a damaged tag view, the error outline listed
only the direct read. Preview and execution both rejected an invalid rename and preserved the source.

The timed `just check-fast` passed in 354.76 seconds including compilation. All 1,370 selected Rust tests and the
installation check passed. The three ignored entries are subprocess helpers. No cases were excluded. The full run of the
fast gate needed macOS temporary file access outside the sandbox. All 21 strict OpenSpec checks passed. The maintainer’s
full `just check` remains pending.

Removed hypothetical CEL inputs, trial answers, the choice threshold and the extra interpreter and execution budget. The
guest reports actual contribution reads separately from effective property reads. Preview asks from the current draft
and checks the supplied answer before writing. Both choice and declaration orders passed in the CLI. The guarded tag
formula produced 5 on its node without a prototype warning. The timed fast gate passed in 332.04 seconds with 1,369 Rust
tests and the installation check. No tests were excluded to meet the time budget. Strict OpenSpec validation passed all
21 items.

Mixed numeric comparisons keep integers exact. Preview and execution both rejected deletion at one above the
floating-point limit and preserved the source bytes. Discovery now waits only when the rule reads a pending argument.
Absolute declaration names use the same catalog inside and outside loops. The CLI checks covered both operand orders,
skipped arguments, local declarations and shadowed tag names.

The first fast run stopped at a macOS sandbox denial in the Rust rename test. The complete rerun passed in 348.92
seconds with 1,372 Rust tests and the installation check. Three subprocess entry points remain ignored. No cases were
removed. All 21 strict OpenSpec checks passed. The maintainer’s full gate remains pending.

### Keep action arguments typed

Removed the evaluator’s string argument parser and second property lookup. The Inspector supplies the accepted
contribution, including plugin changes. The workspace action keeps its matching offer with its validated values. A
dynamic proposal carries its entity kind to the guest, where scalar and list items use the same catalog as explicit
lookups. Discovery still distinguishes pending inputs.

The terminal reproduction rejected a forbidden tag without creating a view file and saved an allowed tag. The compiled
rule tests distinguish a tag from an identically spelled string and preserve property and action identities.

The first fast run stopped when the macOS sandbox blocked a temporary rename. The same gate with filesystem access
passed in 424.95 seconds, including compilation. All 1,374 selected Rust tests and the installation test passed. The
three ignored entries run as subprocesses. No cases were excluded. Strict OpenSpec validation passed for all 21 items.
Full verification remains with the maintainer.

### Cycles, targeted actions and error navigation

The evaluator records pending property reads even when CEL recovers from an operand error. Five cyclic formulas blocked
deletion and left the source unchanged. A skipped self-reference still allowed deletion.

The guest resolves the action name for scalar and list arguments. The editor saved the full target under both an
unconditional rule and an action comparison. A different action failed the comparison and left the view unwritten.

After an inline selection, `E` opens the error outline from Source or Explorer. Dismissal restores the selection.
Opening an error selects the failed property in the Inspector. A draft stays protected.

`just check-fast` passed in 406.78 seconds including compilation. All 1,376 selected Rust tests and the installation
test passed. Three subprocess entry points were marked ignored. No tests were excluded from the gate for this fix. All
21 strict OpenSpec checks passed. The full gate remains with the maintainer.

### Plugin reads and the message bar

A rule that reads an invalid or ambiguous stored deadline now fails even if a later operand returns true. In temporary
projects the rejected deletion preserved the source. A skipped read, key membership and raw view access still worked.

The error outline counts an invalid stored value once and keeps the text editable. Repairing the last error cleared the
count on refresh. A terminal with 14 failing formulas showed `E: 14` in red on the right. The shortcut follows the
active binding. A suspended draft keeps the count visible without advertising the shortcut.

`just check-fast` passed in 398.19 seconds including compilation. All 1,378 selected Rust tests and the installation
test passed. Three subprocess helpers were marked ignored. No new exclusions were needed. All 21 strict OpenSpec checks
passed. The maintainer retains the full gate for finalization.

### Tag identity and error navigation

The shipped evaluator compares named declarations by type and qualified name. On #review, inequality and list membership
both reported a negative count and accepted zero. Comparing the tag left an unrelated failed value unread.

The error outline follows personal Enter bindings and shows the matching hints. A terminal replay moved to the failed
property with Enter and opened it with v. The renderer formats only rows that fit in the pane. With 1,000 errors in a
140 by 36 terminal, median time from a keypress to first output fell from about 12 ms to 4 ms over 14 moves in the debug
build.

`just check-fast` passed in 405.42 seconds. All 1,381 selected Rust tests and the installation test passed. Three
subprocess helpers were marked ignored. The gate needed no new exclusions. All 21 strict OpenSpec checks passed. The
embedded evaluator and the five plugin packages matched the release build. The maintainer retains the full gate for
finalization.

### Identity comparisons and source pane hints

The guest uses the checked operand types to avoid requesting receiver values for declaration equality and list
membership. A tag and its node both passed with a 530,000-character note. The browser saved the rename from
`review.note` to `review.detail`. Adding `has(entity.properties.note)` to the rule blocked the rename and left the
configuration unchanged.

While the error outline is open, the source pane shows the active inspection and return keys and hides the unused Tab
shortcut. A terminal replay confirmed both the default and remapped keys.

The sandbox blocked a temporary file in the Rust rename test after 179.44 seconds. The same `just check-fast` gate
passed with filesystem access in 464.59 seconds. All 1,383 selected Rust tests and the installation test passed. Three
subprocess helpers were ignored. No tests were removed. All 21 strict OpenSpec checks passed. The embedded evaluator and
five plugin packages matched the release build. The maintainer retains the full gate for finalization.

### Declaration identity in lists

Lists preserve references through indexing, iteration, filtering and concatenation. A comparison uses the declaration
kind and qualified name even when a list mixes tags, actions and properties. An explicit field read still requests that
field.

All 25 CLI checks passed, including comparisons with a 530,000-character note. Four terminal replays confirmed that
unrelated renames persisted and synced cleanly, while direct reads and property references blocked the rename and left
the configuration unchanged.

The first fast run stopped after 134.12 seconds when the Python launcher failed in the isolated test home. With Python
on PATH, the next run exposed a compilation budget regression after 40.93 seconds. Restricting type lookups to operands
restored the budget. The embedded evaluator and all five plugin packages matched the release build.

`just check-fast` passed in 397.46 seconds. All 1,383 selected Rust tests and the installation test passed. Three
subprocess helpers remained ignored. No tests were removed and no limits increased. All 21 strict OpenSpec checks
passed. The maintainer retains the full gate for finalization.

### Deferred property and view reads

A local key belongs to the node supplying its map. Both preview and execution refused to delete a parent when a child's
priority was too high or its formula failed. The source and view stayed unchanged. A missing key and a value below the
limit both passed preview.

The existing CEL component requests individual keys during execution. Iteration, size and equality request complete
maps. The initial variables and all replies share the input and fuel budgets. The host uses the workspace's
scoped-tls-hkt crate to lend the document to a synchronous Wasmtime call. Formulas and templates share one table of
calculated rows. Static property references guide evaluation order and protect renames, including branches the last run
skipped. They no longer select values to send or retain.

All 114 runs of the 57 accepted TASK-66 cases gave the same values or errors with deferred and complete maps. The other
31 cases failed at declaration. The guest used 13,111,524 units of fuel with deferred maps and 18,932,325 with complete
maps. This comparison excludes compilation. In separate matched development builds, three warm syncs on 80 nodes had
median times of 1,411 ms against 1,402 ms for a named key and 1,421 ms against 1,429 ms for a dynamic key. Those
differences are too small to claim a speedup.

All 27 CLI identity checks passed, including map-wrapped lists with a 530,000-byte note. A whole-map read still exceeded
1 MiB. The browser accepted the two map-wrapped identity cases when renaming review.note to review.detail. A read of the
property through a map blocked the rename and preserved the configuration.

The final `just check-fast` passed in 430.57 seconds. All 1,385 selected Rust tests and the installation test passed.
Three subprocess helpers remained ignored. No tests were removed. All 21 strict OpenSpec checks passed. The embedded
evaluator and five plugin packages matched the release build. The maintainer retains the full gate for finalization.

### Map ownership during CEL evaluation

Map membership and presence tests inspect keys. Three rules using literal maps now allow renaming review.note to
review.detail. An explicit read of the property still blocks the rename and leaves the configuration unchanged.

Each evaluation owns one handle per node and map kind. A child and a descendant share the same view. Child properties
stay separate because their fallback values can differ. A whole-map read reuses selected values and retains draft reads
and errors. A new evaluation fetches fresh values. The embedded evaluator and all five plugin packages matched the
build.

Two paths to the same 530,000-byte view passed. Reading one property and then the whole map gave the same result in both
orders. Both passed at 520,000 bytes and hit the existing 1 MiB limit at 530,000 bytes. Size, equality and iteration
reported review.score when its formula failed. A short-circuited read passed.

Each tag rule builds its name index on first use for that receiver and rule author. With 1,200 declarations, the median
of three warm debug syncs for 120 distinct keys fell from 950 ms to 575 ms. Repeating one key took 583 ms, previously
582 ms.

`just check-fast` passed in 452.95 seconds. All 1,388 selected Rust tests and the installation test passed. Three
subprocess helpers remained ignored. No tests were removed. All 21 strict OpenSpec checks passed. The maintainer retains
the full gate for finalization.

#### CEL chooses its inputs

The computed guest returns the checked type and source span. It no longer predicts reads. CEL resolves qualified names,
the receiver and its collections as it runs. The host supplies map entries on demand, including contributions for
`this`. Schedule pending calculations from executed reads. Move discovery checks each placement with its arguments. Sync
uses revision 45 to discard cached results from the previous behavior.

A rename keeps the authored CEL and validates the proposed project. In the browser, a skipped quoted lookup and maps
with unrelated fields allowed the rename. An invariant requiring the old key failed and left the configuration
unchanged. Project and local preconditions reported missing lookups when the next edit reached them.

The 88 TASK-66 cases passed. All 114 executions agreed with complete inputs. The CLI returned 2 for all five variants of
the contribution comparison. Move discovery and preview agreed on five argument checks. With the Parent fixture, both
map read orders accepted a 523,605-byte note and rejected one more byte. An oversized read preserved the compiled
program for the next receiver. Rebuilt components matched the embedded evaluator and bundled plugins byte for byte.

The host indexes immutable declaration names when a receiver's properties are first requested. In a debug sync of ten
headings with 1,200 declarations, 120 distinct keys took a median 0.904 seconds across three runs. Repeated reads of one
key took 0.886 to 0.891 seconds across four runs.

The timed `just check-fast` passed in 537.45 seconds. Added the placement regression and excluded no tests. All 21
OpenSpec checks passed. The full gate and archive remain for finalization.

CEL now requests individual node fields. Failed invariants compare the collection sizes and fields read during
execution. Children and descendants share field reads. A whole-map rule checks deferred provider values even after key
membership. Rebuilt the computed guest. The CLI allowed an unrelated rename, rejected a changed source range when the
rule read it, and preserved the source on an invalid deadline. The 1,000-child count passed with more than 1 MiB of
labels. The sandbox blocked the Rust rename test after 134.28 s. The unchanged fast gate passed outside the sandbox in
408.60 s, including compilation.

Membership checks now transfer presence and read metadata. A later lookup or complete map still fetches the value. Rules
validate stored values once per completed map in each evaluation. The CLI allowed child renames under a key-only check
and blocked them when the failed rule also read the changed name. Membership passed on a 1 MiB value. Repeated size
checks passed with 450 and 600 properties. The first fast gate stopped on a sandboxed temporary file in a Rust rename
test. The unchanged gate passed with filesystem access in 363.46 seconds. All 21 OpenSpec checks passed.

Draft entries now carry their bindings even when unanswered. Completing a map reuses the selected entries and records
all draft dependencies once per evaluation. Both lookup orders passed at exactly 1 MiB and failed one byte above it. In
the Markdown creation preview both accepted a 523,213-byte note and rejected a 523,214-byte note. Repeated and
precomputed size checks passed in sync and preview with 110, 140 and 450 inherited properties. Rebuilt and verified the
embedded evaluator. All 21 OpenSpec checks passed. The two fast gates took 426.87 and 425.67 seconds, including
compilation.

The checker and runtime now share the node and contribution contracts. The CLI refused deletion through a property map
and preserved the source. It accepted real nodes through collections. Only the current contribution supplied replace and
union. Short-circuited calls stayed unevaluated. Membership and value reads share one entry charge while each transfer
consumes fuel. Added proptest as a test dependency to compare the production adapter with complete maps across 32 read
orders at the 1 MiB boundary. Both orders agreed in all three CLI examples. Rebuilt and verified the embedded evaluator.
All 21 OpenSpec checks passed. The fast gate passed in 438.91 seconds including compilation, with all 1,391 previous
tests and two new ones.

Kept internal entry IDs out of property maps. Local short and self-qualified names share a draft dependency. The checker
and evaluator use the same mixed numeric operand pairs. Bumped the sync cache revision. The first fast runs reached the
existing compilation limit on 24 repeated child maps. Removing a redundant dynamic overload and enabling link-time
optimization for the evaluator kept this expression at about 39.83 million of 40 million fuel units. The five rebuilt
plugin packages match. CLI previews confirmed local keys with 350,000 and 500,000 characters, correct shadowing, and
agreement between typed and indexed reads around 2^63. Precision loss and overflow still fail when reached. All 21
OpenSpec checks passed. The fast gate passed in 315.49 seconds with all 1,393 previous Rust tests and three new
regressions.

Added a Markdown sync regression for the sum of 24 child maps. The old CLI failed at 24. Grouping numeric signatures and
reducing type allocations restored 24 within the unchanged fuel limit. The limit still applied at 25 maps and at 24 with
50 extra integer declarations. Unary minus on unsigned integers now uses the same promotion rule in the checker and
evaluator. Preview agreed for literals, dynamic operands, casts and property reads through 2^63 and reported overflow
only when it evaluated larger values. The evaluator profile keeps the optimized component separate from the workspace
build. A repeat build took 0.47 seconds with no recompilation and produced identical bytes. All five plugin packages
matched, all 21 OpenSpec checks passed and the fast gate passed in 289.16 seconds with all 1,396 previous Rust tests and
both new regressions.

CEL property lookups accept public names. Only host bindings and action arguments can supply an internal entry ID, which
must match the current receiver. Verified public aliases, stale arguments, literal and computed private names and
short-circuiting. The Inspector shows the cause before the excerpt. Checked multiline and wrapped formulas in an 80×24
terminal with three errors. Rebuilt the evaluator and invalidated cached diagnostics. All five plugin packages matched
the build. The fast gate passed in 289.56 seconds with all 1,398 previous Rust tests and the new terminal regression.
All 21 OpenSpec checks passed.

Kept the original cause separate from the ordered property path. The Inspector shows the cause first. Sync shows the
path before multiline excerpts. The message bar reserves room for the red count during creation, menu selection, command
prompts and editing. Checked fresh and cached sync, local names, a formula and template chain, recovery after repair,
and 80×24 and 30×9 terminals. Rebuilt the evaluator, refreshed the Rust plugin and checked all five packages. Timed just
check-fast passed in 456.26 seconds with all 1,399 previous Rust tests, four new regressions and the install check. All
21 OpenSpec checks passed. The full gate remains for finalization.

### Save edits and report semantic errors

Ardent saves authorized edits that the writer can represent safely. Creation asks only for construction inputs. Tag
assignment and changes to requirements leave existing values and inheritance intact. Explicit stored bindings remain
available. Positional bindings for ordinary fields precede contributions to formulas. Removed comparisons of invariant
failures, bulk filling, draft questions and the guest read lists that selected them.

The Inspector and error outline show failed values and their causes. Project declarations have their own section.
Standalone sync still distinguishes broken declarations from runtime warnings. Verified creation, reopen, repair,
clearing and restoring inheritance, changes to other files, and refusal of actions with false or broken preconditions.

Rebuilt the computed guest and compared it with the embedded component. The timed `just check-fast` passed in 268
seconds including compilation. All 1,458 selected Rust tests and the installation check passed, including the TASK-66
corpus and the terminal workflow for incomplete nodes. Three subprocess entry points stayed ignored. No further
exclusions were needed. All 21 strict OpenSpec checks passed. The maintainer's full `just check` and archive remain
pending.

### Audit of the revised implementation plan

Removed the command and terminal code that extended a creation offer with fields discovered after a preview. One scope
now applies through correction and approval. Removed the unused proposed view replacement, redundant requirement lookups
on writes and invariant checks that loaded views for an edit. Kept precondition inputs, stale approval checks, reference
updates and the contribution read that lets a tag defer an input to its instances.

A required property can store an empty contribution. A caller can supply a writable optional project property or
override a child default. Existing positional inputs keep their order. Updated the OpenSpec changes for commands, format
plugins, tag creation, stored values and project rule repair.

Verified explicit zero, incorrect and valid reference targets, repeat sync, cross-file move and repair, and blocked
preconditions with the CLI. The timed `just check-fast` passed in 382 seconds including compilation. All 1,460 selected
Rust tests and the installation check passed. Three subprocess entry points stayed ignored. No tests were removed from
the fast gate. All 21 strict OpenSpec checks passed. The full gate and archive remain pending.

Core now resolves creation bindings and approval together. Tests cover positional overrides, named child defaults and
stale approvals. Sync and the error outline share the evaluator's declaration checks across enabled formats. A mixed
Rust and Markdown terminal session showed both errors and cleared the repaired one. Listing actions and child types
performed zero optional reference scans. Loading the choices explicitly performed one.

The timed `just check-fast` passed in 4m11s with 1,470 Rust tests and the installation test. Three subprocess fixtures
stayed ignored. The sandbox denied a temporary rename through /.vol, so the passing run used the approved environment
outside the sandbox with all fast checks intact. All 21 strict OpenSpec checks passed. The full gate and archive remain
pending.

A creation parent resolves grants and named defaults from the same assignments. The resulting offer orders positional
inputs and binds the preview scope. Approval includes the defaults for the actual subtree and the ordered ancestor
contributions that a list formula can read. Changing an estimate for count expires its approval while leaving a
sibling's completed approval valid.

The terminal and CLI list actions without collecting choices for optional stored references. Child-type discovery checks
only creation rules. The full action menu checks all relevant actions. Both defer document preparation until a
precondition applies or the receiver needs another projection. Evaluation checks local references against that document.
The first external result or explicit reference loads the selection's projected targets. A cancelled read propagates to
the caller.

The final timed `just check-fast` passed in 5m19s. All 1,475 selected Rust tests and the installation check passed.
Three subprocess fixtures stayed ignored. The fast gate kept all checks. All 21 strict OpenSpec checks passed. CLI
checks confirmed that the parent estimate stays inherited and the supplied priority is stored. The full gate and archive
remain pending.

Creation now collects named defaults once for each parent type in the draft. The preview scope covers possible defaults
for each child type. After the format creates the outline, Ardent uses the actual nodes to bind positional values. The
writer receives checked values in declaration order. CLI, terminal and agent approvals use the same property names.

Creation tracks references in free text when an insertion changes a node path. Fixed String choices stay literal. An
explicit empty reference list stays empty and skips the target scan. Format inputs keep their own defaults.

The final `just check-fast` passed in 6m59s, including compilation. All 1,480 selected Rust tests and the installation
test passed. Three subprocess fixtures stayed ignored. No tests left the fast gate. All 21 strict OpenSpec checks
passed. In the debug build, listing actions with 1,200 named defaults took 0.26 seconds, down from 4.09 seconds. With
47,250 headings, previewing an empty reference list took 0.04 seconds, down from 1.26 seconds. The full gate and archive
remain pending.

### Creation from named inputs

The CLI and command bar accept only named flags after the child type. Hosted plans use the child type as their sole
creation argument and provide named bindings. The format receives its inputs in signature order. Ardent scans the
proposed source, composes the outline and checks stored assignments against actual paths and writable declarations. The
writer receives one checked value per node and declaration. Omitted values remain inherited or produce diagnostics after
saving. Changes anywhere in the tag catalog can expire a partial preview.

In a temporary Rust project, preview requested only the field name and type. Approval saved stats.count as 32 and sync
reported the missing stats.owner. With 1,200 named children and defaults the local debug build previewed a union in 0.21
seconds, down from 3.27 seconds.

The final timed fast gate passed in 316.04 seconds including compilation. All 1,489 selected Rust tests and the
installation test passed. Three subprocess entry points stayed ignored. No tests left the fast gate. The full gate and
archive remain pending.

### Creation review fixes

Every creation approval now includes the tag view revision. Partial previews track parent tags even when the type
already grants creation. Discovery keeps independent type grants if a tag assignment is stale. Execution still checks
that assignment.

Stored flags use all writable declarations, including optional system properties. Only advertised flags select format
inputs. After the child type, --help is a property. Invalid stored values identify the node path and qualified property.
The command bar restores supplied flags and new answers for correction.

Verified all seven cases in temporary projects and a terminal. The first fast run caught a regression in listing actions
for an unconfirmed assignment. The next exposed a numeric YAML fingerprint in the new test fixture. Corrected both. The
final fast gate passed in 545.58 seconds including compilation, with 1,495 Rust tests and the installation test passing.
Three subprocess entry points stayed ignored. No tests left the fast gate. The full gate and archive remain pending.

### Node identity and creation prompts

CEL now compares nodes by evaluation and outline index. The same node compares equal through children and descendants
without reading fields or properties. Each collection retains its own property view. Sync refreshes cached diagnostics
with revision 51. A deletion guard protected a direct child in preview and execution, and a grandchild alone permitted
preview. Reading a broken property still reported its error.

CLI errors and terminal help share the accepted flag, qualified property and owner. Confirmed that the flags in the
missing-input message created a Rust union. The first two fast runs caught wrapping problems in the narrow message bar
and the multiline Markdown hint. Kept the original screen checks and verified both fixes in the final run.

The timed fast gate passed in 343.76 seconds with 1,499 Rust tests and the installation check passing. Three subprocess
entry points stayed ignored. No tests left the fast gate. All 21 strict OpenSpec checks passed. The embedded evaluator
and all 11 packaged files matched the rebuild. The full gate and archive remain pending.

Command bar completion now distinguishes a flag from its value and replaces only the selected text. The menu excludes
flags already present when the cursor moves into a gap. Both review examples and two quoted or joined variants reached
review in a temporary project. Cancellation kept the file intact. Approval wrote one union with the requested field.

The sandbox blocked a temporary write in the Rust rename test after 305.68 seconds. The unchanged fast gate passed
outside the sandbox in 238.06 seconds, including the rename test, 1,500 Rust tests in total and the recipe check. Three
subprocess entry points stayed ignored. All 21 OpenSpec checks passed.

Creation now keeps one optional value per declared format input. The adapter verifies the current bindings before
sending those slots to the plugin. Older components still receive a contiguous prefix and a skipped input before a later
value produces a diagnostic. The new WebAssembly fixture checks omitted values, explicit empty text, false, zero and
reordered bindings. The fast gate includes the format action tests.

Command completion uses source ranges on both sides of the first equals sign. In a temporary project, seven command
drafts reached review and cancelled without a write. Approving a whole quoted assignment inserted one union with the
field type Result<u32, E>. All 270 guest tests, three packaging tests and 21 strict OpenSpec checks passed. All 11
packaged files, the evaluator and scanner fixture matched the rebuild.

The timed fast gate passed in 406.62 seconds with 1,509 Rust tests and the installation check passing. Three subprocess
entry points stayed ignored. The new checks fit within ten minutes without exclusions. The full gate remains pending for
finalization.

The CLI and command bar now share the flag separator rule. Write `\=` in a flag path for a literal equals sign. In
temporary projects, both flag forms produced the same preview and digest for six paths, including Unicode, repeated
equals signs and escaped node path characters. Tab still completed `--name` after a flag for the child `name=ops`.

Creation previews, terminal approvals and hosted plan steps show each prepared stored assignment. The CLI and terminal
wrote the Boolean to `note=ops` and kept the parent values separate. A second sync preserved the saved view. Verified
omitted values, integers, Strings, lists and a cross-file reference. Changing the reviewed priority blocked publication
and preserved both files.

The sandbox blocked a temporary file write in the Rust rename browser test after 349.22 seconds. The same
`just check-fast` passed outside the sandbox in 235.99 seconds, including the rename test. All 1,512 selected Rust tests
and the installation check passed. Three subprocess entry points stayed ignored. No tests were removed. All 21 strict
OpenSpec checks passed. The full gate remains pending for finalization.

Creation now moves tag anchors and project references before it composes children or checks stored assignments. The
proposed outline supplies both the node index and the reference targets. Preview and publication share the relocation
rules. The writer takes the checked entries from the same draft used for review.

A hosted plan checks each step against the preceding edits. Its approval binds the source, parent and declaration
catalog. Execution checks current numbered positions under the project lock. The tests cover a reused path, a child
supplied by a tag, fixed reference choices, literal Strings, repeated references and stale approvals.

The sandbox blocked a temporary file in the Rust rename browser test. The unchanged `just check-fast` passed outside the
sandbox in 254.72 seconds, including compilation. All 1,513 selected Rust tests and the installation check passed. Three
subprocess entry points stayed ignored. No tests were excluded to meet the time limit. All 21 strict OpenSpec checks
passed. The maintainer’s full gate remains pending.

Creation approval now records which files supply the numbered nodes selected in stored references, lists and inline
links. Reordering two identical headings invalidated the old approval for each kind of link. Reordering an unrelated
file kept the approval valid.

Hosted plans recheck positions under the project lock and use the sync result to advance the revisions they reviewed.
The same code handles source edits and workspace moves. The two-step terminal replay completed. A separate three-step
replay added two references to a file that already had one, then edited that file. An outside edit between steps still
stopped the plan.

Unrestricted stored references reuse the target check performed during resolution. Only a target tag requires a second
map. With 47,250 headings, the median peak memory for a typed-reference preview in the debug build fell from 88.4 MiB to
81.2 MiB over three runs. Concurrent tests made the elapsed times too variable to compare.

The first fast gate passed in 284.37 seconds. Its filters missed the new plan regression. Added that regression, the
position tests and two existing move tests to the gate. The expanded `just check-fast` passed in 272.96 seconds,
including compilation. All 1,520 selected Rust tests and the installation check passed. Three subprocess entry points
stayed ignored. No tests were removed. All 21 strict OpenSpec checks passed. The maintainer’s full gate remains pending.

Node creation and project tag creation now bind the checked references to the source used for review. A numbered path
also depends on the positions recorded in views and configuration. An approved plan can still link to a file changed by
its own earlier step. The tag editor and hosted agent submit the reviewed draft, and the host checks it again under the
write lock.

The CLI rejected stale links in a reference, a list and free text after two sections with identical Summary children
swapped places. Fresh previews succeeded. In the terminal, the hosted agent also rejected a changed target when it had
never opened the file. A separate check now catches a file that changed after the agent read it but before it proposed
the tag.

Node and project tag creation now retain the revisions used to resolve each selected reference. Ardent checks those
revisions immediately before replacing the source or recording the tag edit. Both hosted preview tools record the
selected files even when the agent never opens them. Plan review checks disk observations separately from the results of
earlier approved steps.

In disposable projects, swapping sections during each write left the destination unchanged. Sync did not publish the
rejected creation. Both hosted tools rejected changes between preview and proposal, including changes to numbered
positions with identical source bytes. Unchanged proposals, edits to unrelated files and an approved earlier edit to the
linked file all worked.

Both fast gates passed in 274.56 and 257.56 seconds including compilation. The final run passed 1,523 Rust tests and the
installation check. Three subprocess entry points stayed ignored. No tests were removed. All 21 strict OpenSpec checks
passed. The full gate remains pending for finalization.

Prepared creations now carry the project configuration revision, destination tag view revision (including absence),
authored positions, reference observations and the paths and fingerprints of the new subtree. The writer validates the
replacement under the source lock and consumes it once. A failed stored write also clears any staged reorder. DOC-3,
TASK-69 and TASK-70 describe how to extend the contract to other writers.

In disposable projects, Ardent rejected late changes to the destination tag view, project configuration and selected
assignment. A stale or missing outline allowed creation when the original tag owner still existed. Removing that owner
stopped the edit. Changing an unrelated assignment allowed it. Sync did not publish the rejected node.

Both timed fast gates passed in 293.15 and 258.87 seconds. The final run passed 1,529 Rust tests and the installation
check. Three subprocess entry points stayed ignored. No tests were removed. All 21 strict OpenSpec checks passed. The
full gate remains pending for finalization.

### Creation preconditions at publication

Ardent checks whether a source is still tracked and its format plugin matches before using a cached outline to resolve a
tag assignment. Creation records the sources and tag views behind calculated references read by its preconditions. Under
the source lock, the writer verifies those revisions and reruns the preconditions on the original parent with the
current clock. A newly reached reference outside the verified set requires a fresh review.

In temporary projects, creation stopped when an owner was excluded, a selected reference lost its node or tag, or the
time window closed during preparation. The destination stayed unchanged. A skipped reference could change without
blocking the edit. A stale plugin version or hash triggered a scan of the current owner.

The two timed fast gates passed in 304.90 and 309.20 seconds without exclusions. The final run passed 1,531 Rust tests
and the installation check. Three subprocess entry points stayed ignored. All 21 strict OpenSpec checks passed. The full
gate remains pending for finalization.

### Recheck the original parent at publication

Every prepared creation carries its original parent, the child type from the accepted offer and the reference targets
read by its rules. Under the source lock, the writer checks the parent and proposed subtree against one fresh set of tag
assignments. It checks grants and restrictions and evaluates applicable preconditions with current stored views and a
fresh clock. The publisher requires an authorized edit whose bytes match the staged replacement.

In disposable projects, Ardent refused a late change to a deadline read through either the property or the raw view. It
also refused creation when another file lost a tag owner matching the parent. Both cases preserved the external edit and
left no pending writes. A deadline still within the allowed range and an unrelated change that preserved the owner both
allowed creation.

The timed fast gate passed in 287 seconds, including compilation. All 1,533 selected Rust tests and the installation
check passed. Three subprocess entry points stayed ignored. No tests were removed. All 21 strict OpenSpec checks passed.
The full gate remains pending for finalization.

### Simplify CEL scope setup and creation checks

Each CEL scope shares a catalog that collects declarations and qualified types in one pass. Rule checks keep the
arguments and phase together, borrow projected views and check current grants without building another creation context.
A single child lookup borrows its offer or rejection. Inspection can show disabled choices without enabling them for a
later request on the same selection.

Ten CLI comparisons matched the previous binary byte for byte. The new binary accepted a preview digest from the
previous build and wrote the expected Rust field and stored values. Late changes to deadlines, parent ownership and
references read by a rule still blocked publication. Unrelated edits and changes to skipped references allowed
publication.

The first build exposed a single-file browser caller that needs the default candidate. After restoring that default, the
timed fast gate passed in 302.68 seconds. All 1,534 selected Rust tests and the installation check passed. Three
subprocess entry points stayed ignored. No tests were removed. All 21 strict OpenSpec checks passed. The full gate
remains pending for finalization.

### Final verification

The creation fixture now compares the child type with a CEL tag and checks that another child type remains available.
The declaration test saves, reopens and repairs malformed CEL, rejects a stale edit and still rejects a non-Boolean
visibility setting. Three browser tests timed out under concurrent Rust language servers. All three passed with three
workers and unchanged timeouts. The complete rerun used the same limit without excluding tests.

The spec sync updated 11 capabilities, added 11 requirements and revised 40, including six renamed headings. It
preserved every existing scenario. All 46 implementation items are complete.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Ardent supplies the environment and observes the reads CEL executes. Invalid properties stay editable. Readers can
locate and repair failures from the error outline and Inspector. Creation accepts named inputs and checks them against
the proposed nodes. Publication rechecks permissions, preconditions and observed inputs.

On 2026-12-25 the maintainer delegated the full gate. After the last fix, RUST_TEST_THREADS=3 just check passed in 26
minutes 49 seconds. Formatting, Clippy, the workspace build, 1,910 workspace tests, 48 computed guest tests and 11
recipe tests passed. The workspace listed 29 ignored tests. The separate guest workspace passed 270 tests, including the
computed tests. All three packaging tests passed. Strict OpenSpec validation passed for 21 items before archive and 20
afterward.
<!-- SECTION:FINAL_SUMMARY:END -->
