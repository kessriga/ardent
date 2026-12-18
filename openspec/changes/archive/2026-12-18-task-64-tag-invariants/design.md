# Design

## Context

See [the proposal](proposal.md) for the two task examples. Ardent already resolves local contributions through `base`
and `tags` (TASK-63). It also checks required properties on proposed documents and reports missing values during sync
(TASK-61). Those checks can skip an optional property, a receiver without a tag view entry or a project with only plugin
rules. Each can affect an invariant.

The [object model](../../../AOM.md) defines an action as one atomic edit. A command or a hosted plan can invoke several
actions. Decision-12 assigns each write to the host. Decisions 1, 2 and 4 govern anchors, sync and publication of
authored data. Decisions 8 and 11 govern plugin isolation and bounded CEL evaluation.

## Goals / Non-Goals

Use the same effective rules and diagnostics for the Inspector, terminal actions, direct calls, commands and hosted
requests. Keep the existing writers, project lock and recovery contracts. Leave property defaults, required-formula
dependency checks, action signatures and grants intact. No scheduler, new action language or transaction spanning
separate actions is needed.

## Decisions

### Resolve rules by owner

In `ardent-core`, extend the built-in declarations and the existing tag resolution code. Give `#system.rule` base
`#system.tag`, inherited name and description, and required `⁘system.rule.formula` and `⁘system.rule.message`. The
formula is a Formula value. The message is a String. The existing `⁘system.property.formula` still computes a property's
effective value. The intrinsic default is absence for `Rule` and an empty list for `List<Rule>`.

Use a rule's declaring owner and name as its identity. For a precondition, include the action identity on that owner.
Keep the source of each declaration so the editor can distinguish project and plugin contributions. Reject duplicate
identities at load and on edit. Comparing expression text would merge independent rules with different owners.

Give both lists the same fixed `union(this)` protection as `⁘system.tag.requires`. Visit the base and contributing tags
in prototype order, including explicit assignments. Keep a shared ancestor's rule once. Preserve the existing
distinction between an optional tag application and an applied tag. Resolve the action's own prototypes as well as
contributions on the receiving entity's type and tags. Collect every applicable precondition before considering whether
the action is available. Looking only at the first successful grant would let another grant bypass a restriction.

### Keep project and plugin declarations separate

The following schema 1 fragment is proposed for review. The fixture supplies the tags, their properties, the action and
its grant. It uses an independent Boolean `active`, an Integer `count`, optional Integer `frequency` and an ISO calendar
date string `start`.

```yaml
tag-extensions:
  task.task:
    invariants:
      - name: valid-progress
        formula: >-
          !has(entity.properties.frequency) || !entity.properties.active ||
          entity.properties.count < entity.properties.frequency
        message: Frequency must exceed the completed count while this task is active.
  task.recurring:
    preconditions:
      task.markDone:
        - name: period-started
          formula: today >= entity.properties.start
          message: Wait until the next period starts.
```

With two completions out of three, lowering the frequency to two fails. Changing the count to three and completing the
task in one action passes. Deriving `active` from the comparison itself would hide the first violation.

Use the same fields on project tag definitions. In `ardent-format`, read the rule lists from format and view plugin
manifest tag settings. Qualify plugin owners before merging the catalog. Keep provider rules separate from project
extensions. A named action can supply its own checks under its action ID. Resolve action IDs against declarations,
including inherited actions, without requiring a currently enabled offer. Use the existing verb for a built-in action
and its typed selector argument to distinguish choices. A precondition never adds an entry to `actions`.

### Bind only the inputs a check may use

Keep declaration identity, rule data and structured diagnostics in `ardent-core`. Keep CEL execution in `ardent-format`
and its computed guest. In `ardent-cli`, extend the existing computed input builder so rule evaluation can use the same
typed effective values as property formulas. Tag formulas currently receive only `this`. Rules need the receiver's
effective properties even when the receiver is a tag.

| Input | Invariant | Precondition |
| --- | --- | --- |
| `entity.properties` | Proposed values | Current values |
| `node`, `children`, `descendants` | Proposed outline | Current outline |
| `arguments` | Unavailable | Typed arguments by name, including selectors |
| `today`, `now` | Unavailable | One host clock reading |

For a node, expose the same properties through `node.properties` and `entity.properties`. Keep the existing direct child
and descendant order. A non-node receiver has no outline node and empty child and descendant lists. Resolve short
property names in the declaring scope and preserve qualified lookup. Bind the action target as the receiver of a
precondition. Creation checks the parent first and the prospective child and affected ancestors in the result.

The proposed clock bindings are the host-local calendar date as `YYYY-MM-DD` and the same instant as an RFC 3339 string
with its offset. Supply them as input data. Keep guest clocks isolated. Use a fixed clock in tests and obtain a fresh
snapshot for each execution check. Never accept these values from caller arguments or cache a previous pass.

Compile on declaration load and edit. Check the names and scopes of inputs, reject effects and statically invalid
results, and enforce the Boolean result type at runtime. Extend the computed guest's input analysis to track receiver
and argument reads, including dynamic lookups. Defer a rule during discovery if a needed argument is still outstanding.
Once bound, an omitted optional argument is absent. A missing required argument still rejects the invocation.

Rules can guard optional reads. Do not apply the required-property dependency restriction to rule predicates.
Distinguish a missing optional value from a failed provider. Only a successful Boolean true passes. Preserve the
existing input, execution and document limits. Report the rule, owner, target, message and cause on failure.

### Check the current state and the complete candidate separately

In `ardent-cli`, reuse the selection, candidate document and declaration edit paths. The project lock protects the final
checks. Re-read the current inputs after interaction. Never hold a lock across a prompt.

1. Check the original target, revision, effective grants, restrictions, support and typed arguments. Check all
   preconditions on the current state before invoking the operation. Leave the existing review requirement in place.
2. Stage one complete result in memory. Resolve required inputs first. Include proposed source, normalized view fields,
   pending tag assignments, declaration edits, path changes and calculated values. An outstanding draft may still
   collect inputs. It cannot authorize publication.
3. Check every invariant on each affected receiver. Include derived tags, inherited values, named child defaults,
   descendants and ancestors whose formulas read changed children. Account for both old and new parents of a move. Check
   the resolved result once all fields are present. A field-by-field check would reject valid atomic changes.
4. Verify that the inputs and affected set still match before the first write. Reject stale or incomplete evidence.
   Publish through the existing writer and its recovery record where applicable. A rejected candidate must leave nothing
   that sync could finish. Preserve existing recovery for a publication that already started.

Share the checks across source preparation, direct property and deletion paths, single-file saves, workspace review and
publication, stored view edits and configuration writers. Some direct callers skip action preview. The hosted agent
checks each step against the preceding projected result and repeats the checks against actual results on execution. An
earlier committed step keeps its existing outcome.

### Check inherited changes and preserve repairs

For declaration changes, use the existing inventory of tracked outlines and views to find receivers, including those
without local entries. Compare effective rule membership and inputs across the old and proposed hierarchies. Follow
computed dependencies and include changes to membership, order and child values. Where a read is dynamic, compare the
complete relevant input collection. Validate edited entities and every receiver whose rules or inputs change. An
unrelated existing violation must not prevent a repair. Comparing error messages alone could accept a change that keeps
the same message while making the affected data worse.

For external edits, use the same invariant checks after sync resolves anchors and view fields. Report warnings and leave
authored values intact. Include rule declarations and evaluation inputs in view verification so a repeated sync can
replay warnings. A time-dependent precondition has no place in that cache.

### Edit the local declaration

In `ardent-tui`, reuse the Inspector's list, declaration and action views. Show effective rules with their owners,
follow the owner link, and offer append, edit and delete only for writable project contributions. Keep one draft for the
name, description, formula and message. A reader can correct a failed draft or cancel it without writing.

In `ardent-cli`, validate a proposed rule with the owner's current catalog and revision. A new or changed invariant must
hold on the affected receivers before saving. For a precondition, validate its declaration and argument scope. Requiring
it to be true during editing would prevent a reader from declaring a restriction precisely when it matters.

## Risks / Trade-offs

- **Missed checks on optional inputs.** Guard fast paths by the presence of applicable rules as well as existing
  requirements. Test a project with no `requires` and a plugin as the only rule provider.
- **Cost of a shared edit.** Reuse compiled expressions and candidate documents per affected file. Bound evaluation and
  fail the edit if Ardent cannot verify a receiver.
- **Stale approval.** Include relevant view, declaration and plugin revisions in freshness checks. Test a rule input
  changing while source bytes stay identical.

## Migration Plan

Review the proposed configuration and manifest fields before changing the on-disk format. Extend the built-in owner list
in the project guide alongside the implementation. Keep schema 1 and omit empty contributions. No existing file needs
rewriting. Older readers reject unknown keys, so retain the previous configuration and plugin packages for rollback.
Restore them together before using an older binary.
