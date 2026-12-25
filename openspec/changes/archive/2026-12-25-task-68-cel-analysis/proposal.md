# TASK-68 · Evaluate formulas and preserve editable declarations

## Why

Predicting every result of a CEL expression duplicates the evaluator. A real error can depend on tomorrow's data.
Readers need to see and repair it on the affected entity.

## What Changes

- Check declarations with the upstream checker and execute the original formula in the bounded computed guest.
- **BREAKING** Expose entity arguments and nodes as native CEL structs. Use `property(task.count)` for a declaration.
- **BREAKING** Reserve `self` as the owner of local properties. Write `self.priority` in node fields and requirements.
- Keep invalid required and optional formulas editable. Show failures in the Inspector and an error outline grouped by
  node.
- Supply variables and map entries when CEL requests them. Use executed reads to schedule dependent calculations.
- Keep CEL text intact on rename. Report errors when a lookup runs.
- **BREAKING** Save authorized edits with unsatisfied property requirements and failed invariants. Show diagnostics
  after the edit. Only construction inputs can delay creation. Adding a requirement writes no node values.
- **BREAKING** End positional creation arguments at the child type. Accept named flags for construction and stored
  properties. Resolve assignments on the proposed outline before publication.

## Capabilities

### Modified Capabilities

- `computed-node-properties` defines check time, evaluation and required results.
- `ardent-schemas` defines local property keys, preserves explicit values and stores project rules for repair.
- `commands` and `format-components` check preconditions before writing and report invariant failures after saving.
- `node-tags` reserves the local owner and defines how renames affect rules.
- `outline-browser` supports named command flags, diagnostics and repair.
- `rust-format` uses named inputs in creation commands.
- `sync` reports invalid declarations without losing data.
- `source-actions`, `stored-view-properties` and `hosted-agent` separate permissions and construction from diagnostics.

## Impact

Update Core, evaluation, the internal WebAssembly interface, the embedded guest, sync and the terminal browser together.
Update bundled examples directly. This pre-release format change has no migration step.
