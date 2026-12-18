# TASK-64 · Enforce tag invariants and action preconditions

## Why

Lowering an active task's frequency from three to two after two completions would silently finish it. A task waiting for
its next period is valid, yet the reader still needs to know why `@task.markDone` cannot run today.

## What Changes

- Give each rule a name, a pure Boolean formula in Common Expression Language (CEL) and a message. Show its owner and
  the affected entity when a check fails.
- Combine invariants on tags and preconditions on actions through `base` and `tags` with a fixed `union(this)`. A tag
  can add a precondition to an inherited action. Another grant cannot bypass it.
- Check preconditions against current values, typed arguments and one reading of the clock. Explain known failures
  during discovery and check again at execution, including after review. Keep permission checks independent.
- Check invariants on the complete result of one action before saving any part. Include other entities that would
  inherit changed values or read changed children. Allow guarded reads of optional properties in either kind of rule.
- Let readers create, edit and remove local project rules in the Inspector and follow inherited rules to their owners.
  Keep plugin declarations read-only. A valid precondition can be saved while it is false.
- Report external violations during sync, preserve the data and let the reader correct it.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `node-tags` defines `#system.rule`, rule identity, inheritance and validation of affected entities.
- `computed-node-properties` defines the inputs, limits and results of rule formulas.
- `ardent-schemas` records local rules and their action targets in project configuration.
- `format-components` accepts rules on format types, including in single-file mode.
- `stored-view-properties` accepts rules on view plugin tags and checks proposed stored values.
- `source-actions` explains availability and checks each proposed action before publication.
- `commands` rechecks the underlying action after interaction.
- `hosted-agent` uses the same checks for discovery, projected plans and approved steps.
- `outline-browser` supports Inspector navigation, local rule editing and diagnostics.
- `sync` reports violations and preserves a path to repair.

## Impact

`ardent-core` resolves rules. `ardent-format` loads plugin declarations and runs the existing CEL evaluator.
`ardent-cli` supplies the current and proposed values to the checks. `ardent-tui` exposes the rules and their editors.
The proposed optional configuration and manifest fields need format review before implementation. Existing declarations
without rules keep their behavior.

Use fixtures for the task examples. TASK-60 owns the task plugin, scheduling policy and production `@task.markDone`
operation. This change adds no general action scripting, new permissions or automatic repair of user data.
