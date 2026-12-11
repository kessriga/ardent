# TASK-39 · Review plugin workspace edits

## Why

A reader who approves renaming `Engine::reset` needs to see every caller that will change. Another editor can add a
caller while the preview is open, even when the displayed lines still match.

## What Changes

- Give plugins a shared way to describe an action, discover it on a node, and prepare its edits against a project
  snapshot. Create, set and semantic rename expose stable action IDs, typed arguments and a resulting node path.
- Show each replacement under its file and enclosing node. Show line locations for files without an outline.
- Prepare later steps against the files and node paths produced by earlier steps in memory. Bind approval to the
  displayed replacements.
- Let a declaration's rename grant cover its resolved callers inside the project's configured source scope, including
  files without an outline. Reject the entire rename if any replacement falls outside that scope.
- Require fresh review if any input that could change the set of resolved callers changes. Report which edits reached
  disk if publication or sync fails. Save the approved workspace edit before the first write so sync can finish it after
  a restart.

## Capabilities

### New Capabilities

### Modified Capabilities

- `ardent-layout` defines the private record used to recover an approved workspace edit.
- `ardent-schemas` defines workspace action declarations on project tags and per-node overrides.
- `source-actions` defines preparation, write permissions, freshness checks and recovery for workspace edits.
- `hosted-agent` defines how readers review dependent workspace edits and inspect their outcomes.

## Impact

TASK-39 covers the shared action interface, project host and review UI. A test provider supplies the Rust rename
example. TASK-41 supplies the live language server and Rust integration. TASK-33 owns general command discovery and
composition. Existing structural commands and single-file editing keep their current behavior.
