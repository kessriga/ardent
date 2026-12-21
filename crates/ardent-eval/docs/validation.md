# Check a draft or an edit

[Crate README](../README.md) · [Supply inputs](inputs.md) · [API reference](reference.md)

Choose the check that answers your question. A draft can still accept an answer. A finished revision must supply the
required result. An action can also have preconditions on the current receiver.

| Question | Start with |
| --- | --- |
| Can this declaration require the property? | `inherited::RequirementValidator` |
| Can a user answer a missing input? | `ResolvedFile::needs_input` |
| Which questions should a creation form show next? | `ResolvedFile::creation_inputs` or `requirements::check_tag` |
| Does the proposed value satisfy its requirement? | `ResolvedFile::check_required` |
| Did the edit introduce an invariant failure? | `predicates::validate_change` |
| Do the action's preconditions hold now? | `predicates::check` |

## Check a declaration before offering an edit

Create `RequirementValidator::new(&environment)` for the provider revision. Call `catalog` with the proposed definitions
and the environment. Then call `check` for the actual base, ordered tags and optional view entry. A node can combine
declarations that the catalog sees only in isolation.

Suppose `review.total` is required and its formula is `node.properties.score + this.value`. Make `review.score` required
too. An optional dependency can leave the calculation without a result. The validator follows dependencies through other
formulas and reports cycles. It also checks branches that the current data might skip.

When several receivers need the same field, use `requirements::InputOrder::validate` to collect their dependency depths.
Pass the pending fields to `ordered` to visit prerequisites first.

## Decide whether to ask for a value

Register only unanswered fields the caller can write. For a single node, include a `DraftProperty` under its node path
before resolving the file. In this fragment, `field` is a borrowed `DraftProperty` and `path` is the node path in the
proposed outline.

```rust
rules.draft.include(path, field);
rules.resolve(&mut file, &mut receiver, None)?;
let ask = file.needs_input(path, &field.declaration)?;
```

Use `Ok(true)` to ask for an answer. With `Ok(false)`, the existing result satisfies the requirement. If the call
returns an error, report the cause. Asking again cannot repair an invalid declaration or a failed provider.

Consider a required integer with no local value. These examples show why searching a formula for `this.value` cannot
decide what to ask.

| Formula | Result on the draft | What the caller does |
| --- | --- | --- |
| `this.value == null ? 7 : this.value` | 7 | Continue without a question. |
| `this.value * 2` | Needs the local input | Ask for the integer. |
| `this.value == 2 ? this.value : null` with choices 1 and 2 | Only 2 can supply the result | Ask for a choice. |
| `this.value == 3 ? this.value : null` with choices 1 and 2 | Neither choice can supply the result | Report the missing required value. |

For a fixed set of up to 16 eligible scalar choices, the evaluator can try each answer. For larger sets or unrestricted
input, it can ask even when no answer will work. Check the actual answer on the next revision. The
[draft tests](../src/requirements.rs) cover the boundary between 16 and 17 choices.

## Ask creation questions in order

For a new node and its named children, build a map from each draft owner's ID to its node path in the scanned outline.
Keep the pending writable fields separate from the calculations to check. The latter can include read-only results.

1. Set `checks` to the result of `requirements::required_calculations(&defs, &outline, &paths)?`.
2. Build and bind the proposed file. Set `rules.draft` with `DraftInputs::creation(&paths, &pending)?` before calling
   `resolve`.
3. Call `file.creation_inputs(&environment, &paths, pending, &checks)?`. Show the returned fields together.
4. Apply the answers to the draft, rebuild the proposed file and repeat with the remaining fields.

For `review.total = node.properties.score + this.value`, the first question can be `review.score`. After the answer, the
evaluator can decide whether `review.total` still needs its own input. It checks independent branches before returning
questions, so a broken calculation on another child can stop the draft immediately.

For a new tag, use `requirements::check_tag(&current, &proposed, name, &mut outstanding)`. Selecting tags can change the
available declarations and supply inherited answers. Rebuild the proposed catalog after each answer. When the call
succeeds and `outstanding` is empty, the tag has passed the draft checks.

## Check the finished revision

Resolve a fresh proposed file with no pending answers. Propagate a failure from `resolve`. A successful call can still
leave property errors and invariant failures on the file.

- Check each affected requirement with `file.check_required(node, key)`. Include the view entry's own `requires`
  alongside the base and tag keys from `file.required_keys(node)`. A removed provider can leave a required key with no
  bound slot, so a scan of `requirement_errors` alone can miss it.
- Treat zero and `false` as values. Absence, empty text and empty lists fail a required read. A failed calculation
  retains its own error.
- Compare `invariant_failures` with `predicates::validate_change(&before, &after, edited_path)`. A failure on the edited
  receiver blocks the edit. Elsewhere, a new or changed failure blocks it. An unchanged failure on another receiver can
  remain while the user repairs this one.

After a move or deletion, match surviving receivers to their new node paths before comparing failures. For a catalog
change, check the affected files and call `predicates::validate_catalog`. The
[shared CLI validation path](../../ardent-cli/src/sync/validation.rs) handles these comparisons and distinguishes
directly affected requirements from unrelated existing failures.

## Recheck an action before execution

Use the current file and its matching `ActionContext`. Pass the action ID and arguments in an `Invocation`. During
`Phase::Discovery`, rules that need missing arguments can wait. Once the arguments are available, use `Phase::Execution`
with the current receiver and clock. `check_at` accepts an explicit clock for a reproducible check.

A passing precondition grants no action. The host checks membership and permissions, validates the proposed result and
confirms the inputs still match before it writes. For a working example, see
[the action checks](../../ardent-cli/src/sync/actions/rules.rs).
