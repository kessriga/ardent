# TASK-52 · Keep Ardent responsive during background work

## Why

Opening a large file can delay the next keypress while Ardent reads the source and computes highlights and properties.
Sync, edits, language servers and hosted agents each manage their own workers, so quitting during a stall depends on
which operation is running.

## What Changes

- Give startup, file watching, sync, plugin calls, previews, writes and subprocesses one asynchronous execution model.
  Let requests wait for input, locks and external services without dedicating a thread to each wait.
- Keep navigation, resize and quit available during document loading and background work. Ignore obsolete results when
  readers change files, cancel a preview or start another request.
- Limit concurrent CPU-intensive work and isolate blocking calls from terminal input. Allow Ardent to interrupt a
  cancellable scan without disturbing another request.
- Stop and reap owned language servers and agent processes on exit, even if a pipe or startup request stalls.
- Preserve the order and authority of writes. Distinguish cancellation before a write, interrupted publication and a
  committed edit whose sync failed. Let the reader retry sync without repeating the edit.

New commands, key bindings, scheduling settings, plugin interfaces, storage formats and parallel project writes are out
of scope. This change sets no latency target or fixed worker count.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `outline-browser` keeps the terminal responsive under load and rejects obsolete document results.
- `format-components` isolates interrupted scans and preserves the last usable structure.
- `hosted-agent` defines cleanup and handling of late replies when planning is cancelled or the browser exits.
- `source-actions` preserves the outcome of an approved edit when cancellation races with publication.

## Impact

`ardent-cli` owns the Tokio runtime and coordinates project operations and child processes. `ardent-tui` receives events
and keeps control of the terminal. `ardent-format` retains synchronous scanners and asynchronous plugin commands.
`ardent-core` stays independent of the runtime.

Existing one-shot command output, exit codes, project locks, recovery records and installed plugins remain compatible.
The implementation updates the README and tests for terminal interaction, concurrency and recovery.
