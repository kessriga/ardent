# TASK-67 · Resolve entity values and reuse sync diagnostics

## Why

Sync and action checks build terminal documents and read display rows to decide whether a value satisfies a rule. In
TASK-40's comparison, editing one heading in a 51-file project still ran all 257 formula evaluations.

## What Changes

- Give headless callers, the Inspector, sync and rules one way to read a node or tag's typed values, origins and errors.
  Keep local contributions separate from effective values.
- Resolve a file once per input revision for requirements and invariants. Use full evaluation as the reference for both
  the migration and the cache.
- Keep per-file diagnostics between `ardent sync` runs. After an edit, skip calculations and invariants for files whose
  inputs provably stayed the same. Recheck everything when dependencies are uncertain.
- Compare full and incremental results, evaluation counts and timings on both TASK-64 fixtures.

## Capabilities

### New Capabilities

None. The evaluator implements the existing property, Inspector and rule contracts.

### Modified Capabilities

- `sync` extends warning reuse to unchanged files when other files change. A fresh sync and a sync that reuses
  diagnostics must report the same issues.

## Impact

TASK-67 adds `ardent-eval` to the Rust workspace and the fast test gate. It changes how the CLI supplies the Inspector
and checks edits. Only the rebuildable cache under `.ardent/cache/` changes on disk. Schema 1, source files, authored
views, project configuration, plugin interfaces and recovery records keep their existing formats.

Property-level invalidation, changes to Common Expression Language (CEL) analysis and rename checks (TASK-68), and the
shared action executor and publication work (TASK-69 and TASK-70) are out of scope. Sync warnings never authorize an
action.
