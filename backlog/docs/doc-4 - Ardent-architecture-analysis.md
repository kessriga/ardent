---
id: doc-4
title: Ardent architecture analysis
type: other
created_date: '2026-12-18 01:14'
updated_date: '2026-12-18 01:16'
---
The [Ardent Object Model](../../AOM.md) defines an action as one atomic edit. Several components still decide which data
belongs to that edit, which rules apply and when the host may write. The seven reviews of
[TASK-64](../tasks/task-64%20-%20Enforce-tag-invariants-and-action-preconditions.md) exposed the cost of splitting those
decisions across callers.

This analysis describes the TASK-64 worktree on 18 December 2026. The review examples describe failures found and
corrected during development. The proposed boundaries explain how to prevent the same classes of errors. See
[DOC-3, Ardent architecture migration plan](doc-3%20-%20Ardent-architecture-migration-plan.md) for sequencing, task
ownership and exit checks. The applicable specs and accepted decisions govern current behavior.

## 1. The current architecture

Terminal requests, direct calls, commands and hosted plans share parts of the action machinery. Their paths through
source edits, view changes and declaration edits still differ.

```text
Terminal       CLI       Command       Hosted plan
    \           |           |            /
     +----------+-----------+-----------+
                |
       +--------+---------+------------------+
       |                  |                  |
  Source action       Stored edit       Declaration edit
       |                  |                  |
  Prepare source      Prepare view      Resolve new definitions
  Remap paths         Check target      Find affected instances
       |                  |                  |
       +------------------+------------------+
                          |
             Browser document and tag results
                          |
              Computed values and rule checks
```

The diagram follows evaluation. Each writer also has its own publication and recovery obligations. For example,
[source preparation](../../crates/ardent-cli/src/sync/actions/rules.rs) constructs a candidate from source bytes, views
and rewritten references. A [stored edit](../../crates/ardent-cli/src/sync/views/edit.rs) supplies one proposed view. A
[declaration change](../../crates/ardent-cli/src/sync/views/requirements.rs) may affect every receiver of an inherited
value, including nodes with no local view entry.

A shared predicate evaluator can give the correct answer for incomplete inputs. An externally moved child exposed this
problem. An empty tag view at the destination could mean either that the node had no assignment or that its assignment
remained in the original file. A deletion of the parent could then miss a rule that read the child.

There is also a dependency on presentation. A headless action calls
[`browse::action_candidate`](../../crates/ardent-cli/src/browse.rs) and builds an
[`ardent_tui::Document`](../../crates/ardent-tui/src/lib.rs). The document holds property rows, empty-string markers,
requirement errors and invariant failures alongside highlights, editing targets and pickers.
[Rule input construction](../../crates/ardent-cli/src/browse/computed/predicates.rs) reads those rows to decide whether
a value exists. A change to display representation can therefore affect a headless edit.

## 2. A proposed architecture

Apply the single responsibility principle to decisions that change for different reasons. Give each decision one owner
even when several crates supply inputs.

| Responsibility | Question the owner answers | Boundary |
| --- | --- | --- |
| Object model | What does the entity inherit and where did each contribution come from? | Resolve declarations, values, identities and origins. |
| Formula evaluation | What can an expression read and what result does it produce? | Bind typed facts, analyze dependencies and return a value or diagnostic within the budget. |
| Action execution | Can this action start and does its complete result satisfy the model? | Combine grants, provider support, restrictions, freshness, preconditions and invariants. |
| Persistence | Which revision is on disk and how can the host safely publish or recover a change? | Read snapshots, protect writes, detect conflicts and maintain recovery records. |
| Presentation and interaction | What does the caller want to inspect or change? | Display results, collect arguments and submit actions. |

The following arrows show requests and data flow. DOC-3 gives the proposed Rust crate dependencies.

```text
Terminal, direct callers, commands and hosted plans
                       |
                 Action executor
                 /             \
        Resolve and check       Read and publish
           /         \                 |
     Object model   Formula engine   Project storage
                        |
                  Plugin runtime
```

A plugin can determine whether a Rust declaration supports a visibility edit. The model can identify inherited action
declarations. The executor must combine both answers with the receiver's current restrictions and grants. An affirmative
precondition alone never supplies permission.

## 3. One mutation validation boundary

An action is the unit of consistency. A command or hosted plan can coordinate several actions. Each action must satisfy
its own checks, even if a later step would repair an invalid intermediate state.

The current host uses `PreparedEdit`, `PreparedWorkspaceEdit`, `StagedSource` and `Rewritten` for different parts of a
proposal. For a reorder, [`Rewritten::reorder`](../../crates/ardent-cli/src/sync/views/transfer.rs) computes proposed
reference changes. [`reorder::stage`](../../crates/ardent-cli/src/sync/views/reorder.rs) computes changes again while
preparing publication. Both must agree on every affected reference.

Give the executor one complete proposal for the action. It includes the source replacements, stored fields, tag
assignments, declarations, reference rewrites, old and new node identities, deletions and revisions the action read. An
overlay can supply changed data on demand while unchanged data comes from the same snapshot.

```text
Current state + typed request
          |
Check authority, support, restrictions, revisions and preconditions
          |
Prepare one proposed change
          |
Resolve the result across all affected entities
          |
Check requirements and invariants
          |
Verify freshness under the project lock and publish the checked result
```

An operation describes the change. The executor decides whether the change is admissible. A publisher accepts only a
validated change bound to the proposal and its revisions. Rust can restrict construction of that value to the executor.
A preview or an outstanding draft cannot authorize a write.

| Stage | Required behavior |
| --- | --- |
| Discovery | Explain failures with known inputs. Defer checks that need outstanding arguments. |
| Preview | Evaluate the proposal without changing authored data. Release locks during interaction. |
| Execution | Recheck current grants, revisions, inputs and time after approval, before the first authored change. |
| Recovery | Finish the same authorized operation. Continue checking grants, revisions and conflicts. |
| Sync | Report external invariant violations, preserve the data and permit repairs. Ignore time-dependent preconditions. |

The distinction between starting and finishing matters. If a move expires before publication, reject it and leave
nothing that sync could finish. If time expires after the first file changes, complete the same move. Preserve an
external edit and the recovery record if they conflict. The existing
[workspace checks](../../crates/ardent-cli/src/sync/actions/workspace_host.rs) and
[decision 12](../decisions/decision-12%20-%20Ardent-hosts-the-agent-and-applies-structural-source-actions.md)
illustrate these responsibilities.

## 4. One authoritative model of effective values

For a given entity, property and state, every consumer needs the same answer to a basic question. What value applies,
and where did it come from?

A property such as `task.task.frequency` can have a local contribution, an inherited value, a named-child default or a
calculated value. Other properties can receive source facts from a plugin or an intrinsic default. The model resolves
the contributions according to the declaration. A label, row index or formatted string cannot reliably identify the
declaration or distinguish a missing value from an empty one.

A resolved entity should expose its identity, base, additional tags, qualified declarations, local contributions,
effective values and origins. It should also expose applicable actions, rules and relationships. A node has ordered
children and descendants. A tag has no outline node. Resolve a short name in the declaring owner's scope and read the
effective value on the receiver.

| Result | Meaning |
| --- | --- |
| Present | The value exists. Empty text, zero, false and an empty list all count. |
| Absent | The property has no effective value. A successful formula result of `null` leaves it unset. |
| Failed | A calculation, lookup or provider failed. Preserve the cause for the consumer. |

The local contribution must also distinguish omission from an explicit clear. Restoring an inherited value depends on
that distinction.

| Consumer | What it adds to the shared facts |
| --- | --- |
| Property formula | `this`, the local contribution and inheritance operations |
| Invariant | The proposed receiver and its relationships |
| Precondition | The current receiver, typed arguments and a fresh host clock reading |
| Inspector | Labels, origins, formatting and edit controls |
| Sync | Diagnostics and the revisions that determine whether it can reuse them |

Separate node and tag input paths helped explain why ranges, tag lists, base tags and descriptions needed separate
fixes. The [computed input builder](../../crates/ardent-cli/src/browse/computed/inputs.rs) and
[tag input construction](../../crates/ardent-cli/src/browse/computed/predicates.rs) should agree on how to read a typed
property, even when receivers expose different relationships.

[TASK-40](../tasks/task-40%20-%20Extract-the-property-inheritance-model-into-a-reusable-Rust-crate.md) already asks for
an independent caller to resolve properties, named children, action declarations and origins. That makes it the starting
point for the reusable model. Ardent can supply the outline, plugin results and project-specific inputs. The independent
example should need none of Ardent's terminal, project files or plugin runtime.

## 5. One authoritative CEL validation strategy

[Decision 11](../decisions/decision-11%20-%20Users-define-computed-node-properties-with-CEL.md) chose Common Expression
Language (CEL) for computed properties. Rules add a Boolean result requirement. A precondition may depend on an argument
whose value will only be known at execution. Ardent still needs to reject known errors when it loads or edits a
declaration.

| Location in the TASK-64 worktree | Responsibility today |
| --- | --- |
| [Core rule declarations](../../crates/ardent-core/src/tags/rules.rs) | Preliminary checks for Boolean results, scope and effects |
| [Core rule types](../../crates/ardent-core/src/tags/rules/types.rs) | Inference over selectors, calls, operators and collections |
| [CLI predicates](../../crates/ardent-cli/src/browse/computed/predicates.rs) | Owner scope, argument names, provider functions and declaration checks |
| [Guest input analysis](../../guests/computed/src/inputs.rs) | Dependency discovery, function names and argument counts |
| [Computed guest](../../guests/computed/src/lib.rs) | Environment setup, compilation and execution |

The pinned `cel` 0.16.1 implementation parses expressions and expands macros in `Env::compile`. Compilation alone does
not establish every static guarantee Ardent needs. The host and guest currently interpret some of the same expressions.
For example, `[node.name][0]` returns a string. In `children.all(c, c.name.size())` the predicate returns an integer.
Evaluating only against a node with no children can hide that error.

Ardent should supply variable types, property declarations, allowed operations, provider signatures and the expected
result. One language analysis should supply diagnostics, inferred types and input dependencies to its consumers. The
model knows the type of `arguments.property`. The language analysis determines whether adding an integer to it is valid.

Property renames expose the same issue. The current protection uses compiled input information and also searches the
expression text for quoted property selectors. Structured references could distinguish a property reference from
unrelated text. If a dynamic access prevents a safe rename, identify the affected rule and stop before writing.

| Option | Benefit | Cost or question |
| --- | --- | --- |
| Consolidate current checks | Keep compatibility with the current runtime. | Ardent maintains a partial type checker. |
| Adopt a maintained checker | Reduce local language-specific code if it covers the required cases. | Verify compatibility, signatures, WebAssembly support and limits. |
| Restrict the CEL subset | Make static guarantees easier to specify. | Existing formulas may break. This requires a separate product decision. |

Compare the first two options with the same expressions and runtime limits. The investigation has yet to establish
whether a replacement qualifies. Preserve runtime checks for genuinely dynamic inputs, failed providers, type mismatches
and exhausted budgets. Only Boolean true satisfies a rule. An ordinary property formula may return successful absence.

## 6. How the three changes fit together

Consider moving a recurring task between files. Its new parent supplies different defaults, and a view in a third file
contains a reference to it.

1. The executor checks the action against the current receiver, both sides' grants, the proposed placement and the
   current time.
2. The operation proposes source changes, moved view entries, node identity changes and rewritten references.
3. The object model resolves the task and its children at the destination with the new inherited defaults. It also
   resolves the old parent without that subtree.
4. The formula engine evaluates the affected properties and rules with those typed inputs.
5. The executor checks the complete result, including both parents and the third file. It distinguishes a surviving
   unrelated violation from a new failure, even if a sibling inherited another node's path.
6. Storage publishes the checked result and retains enough evidence to recover an interruption.

The move implementation needs no knowledge of recurrence. A new task rule changes the declaration and its dependencies.
All operations that affect those dependencies use the same checks.

## 7. How to verify the architecture

The review fixes provide regression examples. Broader comparisons test the architectural promises across writers.

| Contract | Test |
| --- | --- |
| Caller independence | Submit the same action through each supported caller with identical inputs and a fixed clock. Compare the decision, receiver, rule and effects. |
| Projection correctness | Compare a successful preview with the state after execution and fresh sync. Include views, references and inherited values. |
| Evaluation consistency | Read the same property through the Inspector, a formula and a rule. Compare identity, type, value and failure status. |
| Publication safety | Reject an edit and compare every authored file and pending recovery record with the originals. |
| Recovery correctness | Interrupt each publication step. Verify safe completion or preservation of conflicting external work. |
| Language consistency | Compare declaration checks and execution for statically decidable expressions, including empty collections. |
| Incremental correctness | Compare incremental evaluation against full evaluation after changing source, a view, a declaration or a provider. |

Full evaluation provides a reference for tests. Production can keep incremental evaluation. If they disagree, the
difference identifies a dependency, identity or cache assumption that needs investigation.

## 8. Where to start

1. Separate the reusable inheritance model from its Ardent adapters. Use TASK-40 to establish the boundary and prove it
   with an independent caller.
2. Resolve effective values without terminal rows. Investigate CEL checking in parallel with the model work, then
   consolidate expression analysis and typed input construction.
3. Represent one complete proposed change and compare the checked result with a fresh sync.
4. Make the executor the mandatory consistency boundary. Migrate writers in stages and preserve their recovery
   protocols.

**Open design question.** How much transition policy should the reusable model own? The model is a natural home for
inherited rule membership, origins and the meaning of a valid entity state. It could also judge a proposed transition
given the relevant facts. Ardent must still supply those facts, enforce permissions, invoke providers and publish
changes. The executor remains accountable for the final decision.

Test that division against TASK-40's independent example before expanding its scope. The
[migration plan](doc-3%20-%20Ardent-architecture-migration-plan.md) names the review points and completion checks.
