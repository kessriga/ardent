# TASK-52 implementation

Run `just check-fast` after code or input changes during implementation and review, including the last fix. Use the
existing pseudo-terminal and subprocess fixtures. Coordinate stalls with explicit readiness and release signals so tests
can assert progress before releasing work.

## 1. Runtime and terminal

- [x] 1.1 Add Tokio at the CLI boundary and track session work through shutdown. Test that many pending requests share
  workers, cancellation wakes them and one-shot commands exit with their existing output and status.
- [x] 1.2 Move terminal input, resize, disconnects, signals and deadlines into the event loop. Test quit, interruption,
  output failure and nested document exit. Verify the cursor, screen and terminal modes recover.
- [x] 1.3 Drive plugin commands by wakeups. Test prompt display without another key, resume, cancellation, late replies
      and independent sync while the prompt is open. Retain the existing guest interface.

## 2. Blocking work and format plugins

- [x] 2.1 Bound blocking submissions and await scanner access outside workers. Test a saturated limit and many waiters
  for one scanner. Verify input and an unrelated timer advance and the limit holds after callers leave.
- [x] 2.2 Move compilation, query preparation, scanning, highlighting, property and formula computation off the input
  path. Verify cold and warm budgets, package and cache invalidation, and scanner reuse across preview and sync.
- [x] 2.3 Interrupt cancellable format calls by invocation. Test cancellation before acquisition, mid-scan and during
  handoff. Verify the previous structure survives, the next instance is fresh and another request keeps its budget.
- [x] 2.4 Document how Ardent isolates blocking work in the README. Check the explanation against the saturation and
  interruption tests, including what happens to native work already running.

## 3. Startup, watching and sync

- [x] 3.1 Migrate project and package lock acquisition. Test waiting, immediate busy results, timeouts, cancellation and
      exclusion between separate processes. Verify recovery and post-edit sync reuse the held project lock.
- [x] 3.2 Register watchers before initial sync and deliver startup, theme and refresh events asynchronously. Test an
  edit during a scan, event bursts, permission repair, polling fallback and theme changes during a lock wait.
- [x] 3.3 Load project documents, catalogs, single files and embedded views asynchronously. Test out-of-order opens,
  stale errors and matching structure hashes. Verify single-file browsing leaves no project data.
- [x] 3.4 Test navigation, resize and quit during a stalled plugin call and a held project lock. Confirm another ready
  format opens during preparation. Update README browsing guidance to match observed behavior.

## 4. Language servers and hosted agents

- [x] 4.1 Migrate language server startup, framing, requests, callbacks and pipe writes. Exercise silent handshakes,
  stalled reads and writes, partial frames, late replies and runtime disablement. Verify child exit by process ID.
- [x] 4.2 Migrate hosted agent startup probes, sign-in waits and request I/O. Test stalled pipes and cancellation.
  Verify agent restrictions still apply before sending project data and owned subprocesses are reaped.
- [x] 4.3 Connect both services to browser shutdown. Test hiding Ask agent, cancelling planning, continuing an approved
      edit and quitting with cancelled requests still cleaning up. Verify no late reply changes a new exchange.

## 5. Previews and writes

- [x] 5.1 Migrate action discovery, previews and property operations. Test queued input, stale targets, cancelled
  previews and competing property saves. Verify conflicts preserve the draft and no late result redirects a write.
- [x] 5.2 Serialize approved edits under the existing lock. Stall final rename verification, revoke a grant or change a
      caller, then resume. Verify rejection. Race two approvals for one revision and verify at most one publishes.
- [x] 5.3 Track outcomes through shutdown. Test cancellation before publication, interruption between replacements,
  byte-identical reorder recovery and failed sync after commit. Verify recovery is repeatable and retry only syncs.
- [x] 5.4 Exercise approved agent steps in order. Verify completed steps survive cancellation and later steps stop after
      sync failure. Update the README to distinguish cancellation, recovery and retrying sync.

## 6. Integration checks

- [x] 6.1 Compare the integrated browser under a mixed Rust and Markdown sync with the TASK-52 baseline. Record input
      latency, scanner waits, throughput, CPU, peak memory and shutdown time. Check that background sync still
      progresses.
- [x] 6.2 Check the full diff for remaining per-request threads and blocking waits. Verify one-shot sync and structural
  actions start no background language server and existing installed plugins run without a rebuild.
- [x] 6.3 Format changed Markdown with `just fmt-md`, read TASK-52 back through Backlog and run
  `openspec validate --all --strict`. Verify the last implementation or review fix passed `just check-fast`.
- [x] 6.4 After review, record the maintainer's or explicitly delegated final `just check` result in TASK-52. Leave the
      verification item open until the final changes pass.

## Workflow follow-up

- Sync and archive the OpenSpec change in the implementation PR. Update the Backlog reference to the archived path,
  record the final summary and close TASK-52 after verification.
