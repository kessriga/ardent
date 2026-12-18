---
id: doc-3
title: Ardent architecture migration plan
type: other
created_date: '2026-12-18 01:02'
updated_date: '2026-12-18 01:17'
---
## Start here

Give each decision one owner. A terminal edit, a direct call, a command and a hosted agent must agree on the same action
against the same inputs. A fresh sync must see the result Ardent checked before writing.

Read [DOC-4, Ardent architecture analysis](doc-4%20-%20Ardent-architecture-analysis.md) for the findings from the
TASK-64 worktree on 18 December 2026. Use this plan for sequencing and ownership. The crate names remain proposals. The
[Ardent Object Model](../../AOM.md) defines the terms. The [specs](../../openspec/specs/) and TASK-64's change to them
define behavior. Record implementation plans and results in the corresponding Backlog tasks.

**First decision.** Finish [TASK-64](../tasks/task-64%20-%20Enforce-tag-invariants-and-action-preconditions.md) as a
bounded feature if its final checks pass. Keep the migration in separate changes. Fix any reproducible breach of its
contract before closing TASK-64. Preserve schema 1, command behavior, existing plugin contracts, project data and
recovery records throughout the migration.

Three observations explain the order of work.

- Headless validation calls `browse::action_candidate` and reads `ardent_tui::Document` rows. Separate model values from
  presentation before moving the executor.
- Core, CLI and guest code interpret the same expressions. Decide which checks belong together before extending any of
  the existing checkers.
- Preview and storage both calculate reference rewrites. Prepare each logical edit once, then verify the exact proposal
  at publication.

### Order and task assignments

The numbers identify phases. Each has an exit check below. TASK-40 keeps its existing dependency on TASK-36. Its scope
review can start while TASK-64 finishes. Use the accepted TASK-64 behavior as the comparison baseline before replacing
production code. TASK-66 and TASK-67 can proceed independently once their prerequisites are met.

| Phase | Work | Prerequisite | Backlog task |
| --- | --- | --- | --- |
| 0 | Establish the behavior to preserve | Current branch | [TASK-64](../tasks/task-64%20-%20Enforce-tag-invariants-and-action-preconditions.md) |
| 1 | Map and extract reusable inheritance | TASK-36 and the phase 0 baseline for comparison | [TASK-40](../tasks/task-40%20-%20Extract-the-property-inheritance-model-into-a-reusable-Rust-crate.md) |
| 2 | Choose a CEL validation strategy | TASK-64 | [TASK-66](../tasks/task-66%20-%20Decide-how-Ardent-validates-CEL-formulas.md) |
| 3 | Resolve entities without the browser | TASK-40 and TASK-64 | [TASK-67](../tasks/task-67%20-%20Resolve-entity-values-and-rules-without-the-terminal-browser.md) |
| 4 | Consolidate expression analysis and binding | TASK-66 and TASK-67 | [TASK-68](../tasks/task-68%20-%20Use-one-CEL-analysis-for-declarations-evaluation-and-property-renames.md) |
| 5 | Prepare, check and publish one action | TASK-68 | [TASK-69](../tasks/task-69%20-%20Validate-and-publish-one-complete-action-through-a-shared-executor.md) |
| 6 | Migrate the remaining writers and hosted plans | TASK-69 | [TASK-70](../tasks/task-70%20-%20Route-remaining-action-writers-through-the-executor-and-isolate-publication.md) |
| 7 | Isolate persistence and remove transitional code | Phase 6 | [TASK-70](../tasks/task-70%20-%20Route-remaining-action-writers-through-the-executor-and-isolate-publication.md) |

Review a separate storage crate or a recovery protocol change only if the need arises in TASK-70.

TASK-60 depends on TASK-61 and TASK-64. Keep scheduling and recurrence in TASK-60. Do not make the entire migration a
prerequisite for the task plugin. If both efforts overlap, route new plugin actions through the same host as existing
actions. Use the existing count and frequency fixture to prove atomicity in phases 3 through 6.

## Target ownership

| Owner | Decision it makes | What it receives or returns |
| --- | --- | --- |
| `ardent-model` (new) | Which declarations and contributions apply, in what order, and from whom? | In-memory entities, qualified members, effective values and origins |
| `ardent-core` | How does Ardent represent outlines, anchors, views, declarations and action requests? | Ardent types and conversions to the reusable model |
| `ardent-eval` (new) | Which facts does an expression receive and what did evaluating it produce? | Typed inputs, calculated values, dependency information and diagnostics |
| `ardent-format` and the computed guest | How do providers and CEL programs run within their limits? | Verified providers, function signatures, compiled expressions and bounded execution |
| `ardent-actions` (new) | Can this action start and does its complete result satisfy the model? | A preview, a rejection or a validated change for one execution |
| Project storage in `ardent-cli`, later `ardent-project` if justified | What is on disk and how can Ardent publish or recover a change safely? | Snapshots, revision checks, locks, writes and recovery records |
| `ardent-tui`, CLI commands and hosted agent | What does the caller want, and what should the reader see? | Requests, answers, previews and rendered results |

A dependency arrow points from a consumer to a dependency. These are allowed directions for the affected code. Keep
unrelated dependencies unchanged.

```text
ardent-core    -> ardent-model
ardent-source  -> ardent-core
ardent-format  -> ardent-core
ardent-eval    -> ardent-core, ardent-source, ardent-format
ardent-actions -> ardent-core, ardent-eval
ardent-project -> ardent-core, ardent-actions, ardent-eval, ardent-format   (conditional)
ardent-tui     -> ardent-core, ardent-source
ardent-cli     -> application crates and adapters
```

Keep `ardent-core` at the bottom of the Ardent-specific graph. The reusable model has no Ardent dependencies. The host
supplies source facts and provider results. Only the CLI connects the terminal, commands, agent and project services.
Keep `ardent-execution` responsible for running callbacks and cancellation.

## 0. Establish the baseline

1. Read TASK-64, its OpenSpec scenarios and decisions 1, 2, 4, 8, 11 and 12. Keep the distinction between an atomic
   action and a command or hosted plan that can run several actions.
2. In TASK-67, extend the map below with each writer's checks, affected entities, first durable intent, first change to
   authored data and recovery path. Include direct calls that bypass preview.
3. Match the acceptance cases at the end of this plan to existing tests. Add missing comparisons with the first change
   to each path. Preserve the existing failure cases and expected diagnostics.
4. Record cold and warm runs with the same build, machine and inputs. Reuse the TASK-64 examples of 500 headings with a
   required calculation and an invariant, and one changed file in a 51-file project. Count evaluations as well as time.

Start with these paths under `crates/ardent-cli/src/`. The final column identifies the contract each migration must
preserve.

| Path | Current handoff | Preserve |
| --- | --- | --- |
| `sync/actions.rs` | `Selection::commit_reviewed` stages source and view changes | Reorder and creation receipts |
| `browse/single.rs` | `prepare_single_edit` then `source::replace_opened` | The opened file and its revision |
| `sync/views/edit.rs` | `check_view_rules` then `save_checked` | Cancellation and stale input checks |
| `sync/definition_edit.rs`, `sync/views/rename.rs` | Configuration and coordinated property writes | Defaults, reference updates and checks on other files |
| `sync/actions/workspace_host.rs` | `publish_workspace` and `recover_workspace` | Review identity, checkpoints and conflicts |
| `agent/plan.rs` | `ReviewedPlan::execute` calls the source or workspace writer per step | Projected results and completed steps |

**Exit.** For TASK-64, record the final full gate, archive the OpenSpec change and verify the resulting specs before
closure. Use the accepted TASK-64 revision for comparisons. Collect the writer inventory and measurements as part of the
migration work, without extending TASK-64.

## 1. Confirm TASK-40's scope and extract the reusable model

TASK-40 currently asks for an independent Rust crate and an example outside Ardent. Its four acceptance criteria cover
the following work. Start with `backlog task 40 --plain` and check for changes since this plan.

| Criterion | Investigate | Proof to supply |
| --- | --- | --- |
| 1. Independent caller | Identify data the resolver needs from its caller. Remove file paths, terminal rows and plugin handles from its public API. | A small non-Ardent example resolves an instance in memory with only the new crate. |
| 2. Inheritance | Trace `TagDefinitions::visit_prototypes`, `replacement_value`, `union_value` and `action_declarations`. | Tests cover multiple roots, shared ancestors, ordering and unrelated declarations with the same local name. |
| 3. Origins and defaults | Trace `tags/child_defaults.rs` and `sync/views/defaults.rs`. Separate matching a named child in an outline from choosing its inherited value. | The example reports the declaring owner, contributing origins, inherited child defaults and local overrides. |
| 4. Ardent adoption | Find callers in tags, computed properties, creation, discovery and the Inspector. Include the guest workspace, which also uses `ardent-core`. | Ardent calls the same API. Grouping, values, permissions and stored data match the baseline after reopening. |

Compare the task with the completed work in TASK-62, TASK-63 and TASK-61 and the rules in TASK-64. List each behavior as
reusable resolution, Ardent-specific input or host policy. For example, the model chooses the inherited action
declarations. The format plugin reports support. The host checks authorization.

**Review before extraction.** Confirm which shared value types move below `ardent-core`. The current tag code depends on
`FieldValue`, `ViewEntry`, action types and configuration. Moving the whole tags module would carry these dependencies
into the new crate. Move only the types needed for resolution and adapt the rest in core. Test a caller-supplied formula
result before introducing an evaluator interface. The example must demonstrate how a caller obtains the effective value
and its origin without embedding an Ardent provider.

Let the model resolve inherited rule membership and origins through the same mechanism where possible. TASK-40 does not
require a CEL runtime, authority to write or a general action executor. Seek explicit scope approval before adding a
reusable API for transition policy.

**First review deliverable.** Show the maintainer a small public API, a worked example with two same-name properties and
a map of old callers to the new API. Agree on the boundary before moving production code.

**Exit.** All four criteria pass. Remove the displaced lookup logic as callers switch. Confirm the new crate builds
without Ardent, Wasmtime, a terminal, project files or an outline.

## 2. Decide how to validate Common Expression Language (CEL) formulas

Run a separate investigation under `spikes/`. Record the results and a Backlog decision before changing evaluators.

1. Trace the preliminary Boolean check in `crates/ardent-core/src/tags/rules.rs`, inference in `tags/rules/types.rs`,
   required formula checks in `tags/requirements.rs`, CLI declaration checks and the computed guest's input analysis.
   Include the two workspaces' CEL feature flags and the functions the guest registers.
2. Run the same expressions through the current evaluator, a consolidated version of the existing analysis and any
   viable implementation with static checking. Include nested maps and lists, comprehensions over empty children,
   overloaded operators, plugin calls, typed selectors, optional reads and genuinely dynamic values.
3. For each option, record accepted and rejected declarations, inferred reads, runtime results, diagnostics, build
   targets, execution limits, package size and timing. Test the actual WebAssembly boundary. A native example alone
   cannot establish compatibility.

**Decision rule.** Prefer a maintained checker if it preserves existing valid formulas, detects known invalid ones,
supports provider signatures and fits the isolation and work limits. Otherwise consolidate the current analysis and
document its static limits. Restricting the language requires a separate behavior proposal and migration plan. Keep the
current evaluator until a candidate passes these checks.

**Exit.** Ask the maintainer to review the comparison and accept a strategy before phase 4. The decision names the owner
of type checking and dependency analysis, the checks at load time, the checks deferred to execution and the fallback if
integration fails.

## 3. Resolve entities without constructing a terminal document

Start with one stored property on a tagged node. Follow it through `browse::action_candidate`, `browse::assemble`,
`browse/computed/inherited.rs`, `browse/computed/inputs.rs` and `browse/computed/predicates.rs`.

1. Build a read-only result for an entity at a known project revision. Use entity and declaration identities for lookup.
   Keep typed local contributions, effective values, origins and diagnostics separate from display rows.
2. Distinguish an omitted local contribution from an explicit clear. Represent the effective result as present, absent
   or failed. Preserve empty text, zero, false and empty lists as present values.
3. Feed node and tag facts through the same lookup rules. Keep the receiver's values and the declaring owner's name
   scope distinct. Preserve ordered children, descendants, computed values, tag metadata and plugin errors.
4. Have sync, rule checks and the Inspector consume that result. The terminal builds rows, editing targets, pickers and
   highlights from it. Move the shared evaluation code into `ardent-eval` once it compiles without
   `ardent_tui::Document`, CLI `Report` or filesystem discovery.

**Exit.** Run the same fixtures through a headless caller and the Inspector. Compare typed values and diagnostics for
nodes and tags. A display-only change cannot affect a rule. Required calculations and invariants reuse the same resolved
state in one sync pass.

## 4. Consolidate formula analysis and typed inputs

Implement the phase 2 decision. The host supplies the owner scope, declarations, allowed inputs, function signatures and
expected result. One analysis supplies diagnostics, types and dependencies to all consumers. Reuse its resolved
references for property rename checks. Block unsafe renames and identify the rule when dynamic access prevents proof.

| Consumer | Additional inputs and result policy |
| --- | --- |
| Property formula | Supply `this` with local and inherited operations. Successful `null` means absence. Preserve cycle checks and the dependency rules for required formulas. |
| Invariant | Supply the proposed receiver and its relationships. A guard may read an optional property. Exclude action arguments and time. |
| Precondition | Supply the current receiver, typed arguments and one fresh host clock reading per action check. Defer unknown arguments only during discovery. |

Reject known invalid declarations before invocation. Keep runtime checks for missing data, provider failure, wrong types
and exhausted budgets. Only Boolean true satisfies a rule. Keep the host ban on effects and the guest's execution
limits. Invalidate compiled analyses when the owner scope, declarations, action signature or provider functions change.
Never cache the clock or a previous precondition pass.

**Exit.** The phase 2 examples run as regression tests. Loading, editing and executing a rule agree on all statically
known cases. A property rename no longer depends on searching formula text for quoted names.

## 5. Take one source edit through the full action lifecycle

Use a Markdown heading rename with a stored value and a reference in another file. Exercise it through direct execution
and preview. Start inside the CLI, then extract `ardent-actions` when the same interface serves both.

1. Capture the current inputs, including source, declarations, relevant views, provider revisions and any earlier
   projected steps. Distinguish a missing optional value from an unresolved or conflicting assignment.
2. Resolve the receiver, action and arguments. Check grants, restrictions, support, freshness and preconditions. Passing
   a rule grants no permission. A draft can request missing inputs without authorizing a write.
3. Have the operation prepare one proposed change. Include source replacements, stored fields, tag assignments,
   configuration and reference rewrites, old-to-new node identities, deletions and the revisions it read. Reuse
   `PreparedEdit`, `StagedSource` and `Rewritten` where they already describe these facts.
4. Read the proposed state as the current snapshot plus those changes. Resolve affected entities across both states,
   including ancestors, moved descendants, other files, inherited defaults and computed dependencies. For dynamic reads
   check the complete relevant collection. Reject the action if the host cannot establish the affected state.
5. Check requirements and invariants on the complete result. Track surviving entities across path changes. Compare rule
   identity and inputs so an unrelated existing violation does not block a repair.
6. When review is required, show the proposal and release locks during interaction. For every execution, recheck grants,
   revisions, the clock and rule inputs under the project lock. Reject stale approval. Only the executor can construct a
   `ValidatedChange` for the checked proposal and revisions. The publisher consumes that value once.

Unify the logical rewrite now calculated by `Rewritten::reorder` and `views::reorder::stage`. Let storage verify the
original bytes, serialize the checked result and maintain its recovery record. Avoid recomputing the intended edits
during publication.

**Exit.** Preview cannot publish. Changing only a stored input after preview can invalidate approval. Rejection
preserves the source, configuration and views and leaves no pending write. On success, fresh sync reproduces the checked
state, including the reference in the other file.

## 6. Migrate one writer family at a time

For each row, route all applicable callers through the executor. Keep operation-specific preparation and existing
publication safeguards. Remove the old decision path after the comparison tests pass.

| Order | Writer family | Required comparison |
| --- | --- | --- |
| 1 | Remaining source edits, creation, deletion, sibling moves and standalone mode | Required initialization, cancellation, renumbered siblings and plugin rules work without assuming a project exists. |
| 2 | Stored fields, tag assignments, clear and restore | Direct edits and Inspector edits agree. Reject an unreadable or possibly moved assignment before destructive changes. |
| 3 | Defaults, tag and property declarations, choices and local rule editing | Check affected instances without local entries. Preserve plugin ownership. Allow a valid false precondition. Reject a newly broken invariant. |
| 4 | Cross-file transfers, workspace edits and recovery | Check both parents and all rewritten references. Interrupt each publication step and preserve external edits during recovery. |
| 5 | Hosted plans, commands and direct callers | Preview step two against step one's projected state. Repeat checks after approval. Recheck each action at execution and report earlier committed steps. |

A command can invoke several actions. Preserve each action's boundary. A later step cannot repair an invalid earlier
step. Recheck the underlying action after a command prompt. Preview and discovery leave authored data unchanged.

Separate **starting** an action from **finishing** it. Until the first change to authored data, expiry blocks the
action. Remove any staged intent for a rejected action. After publication starts, finish the authenticated operation
even if the clock advances. Continue checking revisions, grants and conflicts. Preserve the recovery record if external
work prevents safe completion.

Sync uses the same resolution and invariant checks on external edits. It reports violations, preserves authored data and
permits repairs. It never treats a time-dependent precondition as a data violation.

**Scope check before row 4.** If the recovery protocol needs to change, propose a separate task and get approval for any
on-disk change before implementation. Continue reading existing recovery records.

**Exit.** Every action writer in the inventory has an executor entry point, a tested rejection path and a documented
publication or recovery path. Test both sides of the first write with the clock and interruption cases in
`agent/plan/tests/relocation.rs`.

## 7. Isolate persistence and finish the migration

Keep project discovery, snapshots, project locks, revision checks, publication and recovery together behind the storage
interface. Define the operations the executor needs in `ardent-actions`. Let the storage adapter implement them. Keep
checks for starting a new action separate from the existing recovery entry point.

Extract `ardent-project` only when it can implement the interface without importing the CLI or terminal, and a headless
caller can use it. Otherwise retain a private CLI module and record the remaining dependency. Remove temporary
conversion layers, duplicate evaluators and obsolete writer paths. Update the crate map in the project guide and keep
the AOM and specs aligned with observable behavior.

**Exit.** Check the dependency graph with `cargo metadata --locked --no-deps --format-version 1`. A headless test can
resolve, preview, reject, publish and recover an action without a terminal document. A new action needs preparation and
provider support only where applicable. It inherits the shared validation and publication checks.

## Verification and rollback

Use the following comparisons throughout the migration. Keep the tests with the code that owns each decision.

| Test | Expected evidence |
| --- | --- |
| Same action through supported callers | Same decision, rule identity, receiver and proposed effects with the same inputs and fixed clock |
| Several changes to one task | With count 2 of 3, lowering the frequency to 2 alone fails. Setting count to 3 and active to false in one action passes. |
| Successful preview followed by execution and fresh sync | Same effective values, assignments, references and affected nodes |
| Invalid action or stale approval | Unchanged authored bytes and no recoverable rejected edit |
| Incremental versus complete evaluation | Same typed results and diagnostics after source, view, provider and declaration changes |
| External violation and repair | Repair one invalid task while an unrelated violation survives a path change |
| Performance | Compare phase 0 fixtures. Investigate extra scans, guest starts or repeated evaluations before accepting a slowdown. |

Use one task branch per approved task. Add each new crate and its relevant tests to `just check-fast` in the same
change. The recipe names packages explicitly. Run it after code or input changes during review. If a change affects
guests, follow the [guest guide](../../guests/README.md) for native tests, packaging and rebuilding the affected
components. Check both workspaces' lockfiles.

Format changed Markdown with `just fmt-md` and read Backlog records back through the CLI. Use OpenSpec for behavior, CLI
or format changes. Validate changed specs with `openspec validate --all --strict`. At finalization the maintainer runs
`just check` unless delegated. Record the result in the task before closing it.

If old and new paths disagree, stop that migration step. Reproduce the difference against the applicable spec. Keep the
existing writer in service until the new path passes. Compare both paths in tests without publishing twice. Revert an
isolated refactor if needed. Resolve an interrupted publication with its recorded recovery protocol before switching
implementations.
