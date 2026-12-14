---
id: TASK-52
title: Migrate Ardent to asynchronous execution
status: Done
assignee:
  - '@codex'
created_date: '2026-12-12 21:02'
updated_date: '2026-12-14 01:56'
labels: []
dependencies: []
references:
  - TASK-33
  - openspec/changes/archive/2026-12-14-task-52-async-execution
type: task
ordinal: 52000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Ardent starts separate workers for sync, edits, language servers and hosted agents. Each subsystem handles waiting,
cancellation and shutdown on its own. Migrate the application to a common asynchronous execution model so pending
operations can share resources and the terminal stays responsive.

TASK-33 uses asynchronous Wasmtime calls for plugin commands from the outset. It can proceed independently of this
migration.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Startup, file watching, sync, plugins, action previews and edits share an async execution model.
- [x] #2 Language servers and hosted agents use the same async model for requests and subprocess I/O.
- [x] #3 Waiting for input, locks or external services requires no dedicated thread per pending operation.
- [x] #4 Blocking and compute-intensive work leaves other tasks responsive. Document how Ardent isolates it.
- [x] #5 Tests cover navigation, cancellation and quit during a stall, terminal restoration and child process cleanup.

- [x] #6 Concurrent edits preserve permission checks, reviewed revisions, write ordering and interruption recovery.
- [x] #7 Tests distinguish a cancelled edit from a committed edit followed by a failed sync.
- [x] #8 The terminal, one-shot CLI commands and existing plugin interfaces retain their behavior.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 README and specs match the new behavior
- [x] #2 OpenSpec change archived in the same PR when the task has one
- [x] #3 For code changes, record the maintainer’s passing full `just check` after the last fix.
- [x] #4 For planning or prose changes alone, the documentation checks pass.
- [x] #5 Changed Markdown is formatted with rumdl.
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Proposed sequence for review

1. Test a stalled rename check and a competing sync. Cover cancellation before a write, partial publication and sync
   failure after a write.
2. Let the CLI own one async runtime. Keep terminal state local. Wake the browser on input, command responses and
   completed work.
3. Move startup, file watching, document loads and sync onto that runtime. Bound blocking file and plugin work. Keep the
   existing lock policies.
4. Use async requests and pipes for language servers and hosted agents. Stop and reap children on exit.
5. Migrate previews and writes. Preserve the project lock, grant and revision checks, write order and recovery. Retry
   only sync after a committed edit.
6. Verify terminal restoration, navigation under load, one-shot CLI behavior and plugin compatibility. Document how
   Ardent isolates blocking work.

Benchmark before choosing the scheduler. Compare Tokio blocking calls with a concurrency limit, cooperative Wasmtime
calls and a dedicated Rayon pool. Use the same Rust and Markdown scanners, check outputs, and measure terminal latency,
contention, scan rate, cancellation, shutdown, CPU and peak memory.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Benchmark at fcb71ab on arm64 macOS. In 28 release runs, all completed Rust and Markdown scans matched the synchronous
reference. The main comparison used two Tokio workers, two concurrent scans and four runs per configuration. Bounded
blocking, cooperative Wasmtime (100,000 fuel per yield) and Rayon achieved 51.9, 45.1 and 46.2 background scans/s. Their
99th-percentile key acknowledgments took 0.47, 0.56 and 0.73 ms. A small request for the same scanner waited 34–41 ms at
the median.

In a paired check, interrupting a blocking Rust scan with a Wasmtime epoch cut median quit-to-scan-stop time from 35.9
to 0.16 ms. Throughput fell from 44.7 to 40.7 scans/s. Rayon had no consistent lead across worker counts. Consider
bounded Tokio blocking with interruption for cancellable scans. Preserve the existing async command path and protect
writes from cancellation.

The probe measures scan calls and key dispatch. It excludes rendering and cache writes. Separately, the installed
browser listed 21 new files in a median 2.65 s during navigation across three trials. Full application comparisons await
integration.

The CLI initializes one Tokio runtime. Two runtime threads handle timers and subprocess I/O. Two to four blocking
workers run native calls. corosensei and scoped-tls-hkt let synchronous callbacks suspend at nested waits without
sending borrowed state to another thread. futures-util supplies the terminal event stream adapter. No guest or storage
format changed.

Integrated browser probe on arm64 macOS, three runs per binary. With the browser open, add ten Rust files, ten Markdown
files and a final marker. Send alternating j and k keys about every 45 ms. Measure until the marker appears. Each
subsequent one-shot sync found all 23 files with zero rescans.

| Median across runs | Installed browser | Instrumented test build |
| --- | ---: | ---: |
| Time to list all additions | 5.15 s | 10.03 s |
| New files per second | 4.08 | 2.09 |
| Key to next output, median | 0.62 ms | 0.78 ms |
| Key to next output, 99th percentile | 5.52 ms | 5.91 ms |
| Browser CPU time | 4.41 s | 9.45 s |
| Peak resident memory | 77.3 MiB | 102.7 MiB |
| Quit through process exit | 4.47 ms | 41.02 ms |

The test build recorded 23 scanner acquisitions per run. Median waits ranged from 0.017 to 0.019 ms and the longest took
0.037 ms. This workload did not force same-format contention. Only the earlier paired scanner probe measured both sides
of that wait.

The installed browser uses release optimizations. The test build leaves workspace crates unoptimized. Other tests ran
during these trials, and unrelated redraws can contribute to the first output after a key. These results confirm
progress under load. They cannot establish a performance change. The earlier 2.65 s installed run also shows how much
the host load varied.

In a separate pseudo-terminal probe, a full timing pipe held the Rust scanner after acquisition. Markdown navigation,
resize and terminal restoration completed before the pipe drained. The process exited after release. The temporary
timing hook was removed.

Implementation checks on arm64 macOS passed after the settings input-order fix. RUST_TEST_THREADS=4 just check-fast
passed 895 Rust tests and one installation recipe test. Seven Rust test entries were ignored by the harness. All 37
selected browser tests passed, including output failure, disconnect, interrupted startup, settings navigation and
stalled language server cleanup. The CLI tests covered cancelled scans, racing approvals, revocation during rename
verification, partial publication, byte-identical reorder recovery and retrying sync after a committed edit. Strict
OpenSpec validation passed all 20 items.

The worker limit bounds active callbacks. Suspended requests retain their stacks and resume on their original worker. A
native call on that worker may delay resumption. On older Unix filesystems without exclusive rename, first-time
directory publication still uses the native parent directory lock in ardent-core. The maintainer's full just check
remains pending after review. Keep TASK-52 and the OpenSpec change open.

Review fixes keep unclaimed save, tag, create, move and approved dialog results through terminal restoration. The CLI
reports a failed sync after a committed edit. Source reloads and tag lookups now finish independently. The browser
checks the tag target before replay, drops queued outline keys on focus changes and cancels superseded settings
requests. A parked agent request carries its submitted revision through clarification. An available scanner can run
inside another Tokio runtime. A wait that would nest runtimes returns an error. Queue rejection leaves the tag draft
available for retry. The event loop now delegates document loading, embedded sessions, editor polling and input
dispatch.

The review run caught a save cancelled while waiting for the project lock. The CLI now preserves that cancellation so
quitting before publication succeeds. A committed edit followed by a failed sync still reports an error. On arm64 macOS,
RUST_TEST_THREADS=4 just check-fast passed 903 Rust tests and one installation recipe test after the last fix. Seven
Rust test entries were ignored. All 37 browser tests passed. Separate pseudo-terminal checks confirmed that a live
refresh no longer strands tag assignment, changing focus drops queued outline keys and a later file open supersedes
settings. The maintainer’s full just check remains pending.

Second review fixes preserve unread write errors on quit and keep agent prompt text in order during file loads. The
terminal normalizes input before buffering it. Slow choice lookups show pending input and redraw on resize. The worker
reserves its stack before taking a draft. The scanner test now uses Wasmtime’s test-only call hook to pause a running
guest and checks for an interrupt trap before the host checks cancellation.

On arm64 macOS, RUST_TEST_THREADS=4 just check-fast passed 908 Rust tests and one installation recipe test. Seven Rust
test entries were ignored. All 38 selected browser tests passed. Separate pseudo-terminal runs confirmed Ghello and
Gquestion during a slow open and verified that leaving the outline discards queued keys. The full just check remains
with the maintainer.

Third review fixes restore the moved node, expanded rows and saved property cursor before replaying input. Replay stops
at an approval. A completed load that reports WouldBlock now shows its error. Opening a local tag draft no longer
reserves a worker. Project and package lock waits share the same cancellation checks.

The browser accepts input while the initial theme waits for a plugin update. Disabling a language server stops it even
if sync is waiting for the project lock. The agent reads notifications while writing results. A write that takes longer
than 30 seconds ends the request. This limit does not apply to answer time.

The first verification run hit a busy lock between steps of an isolated agent review. Ardent now explicitly unlocks the
project after staging each step. A separate check confirmed that a duplicate descriptor can keep the lock after close,
though the failed run did not identify a lock holder.

On arm64 macOS, RUST_TEST_THREADS=4 just check-fast passed 915 Rust tests and one installation recipe test after the
last fix. Seven Rust test entries were ignored. All 40 selected browser tests passed. Separate pseudo-terminal checks
covered two successive moves, quitting while a plugin update held the lock, disabling a server during a blocked refresh
and sending a 190,547-byte result while the agent fixture sent a large notification. Filling both pipes and the queue
produced the expected timeout. The full just check remains with the maintainer.

Fourth review fixes keep edits typed after S with the requested settings file. Tag deletion and inheritance changes
require fresh input after the warning appears. During single-file startup, q and Esc still quit after navigation.
Changing a picker value cancels the previous preview.

Opening a file now releases the shared lock before reading files or evaluating formulas. A later open can use the same
verified code with independent view plugin instances. Only the latest open returns its caches. The CLI reports deferred
signal errors after cleanup.

On arm64 macOS, RUST_TEST_THREADS=4 just check-fast passed 921 Rust tests and one installation recipe test after the
last fix. Seven Rust test entries were ignored. All 41 selected browser tests passed. Two terminal checks timed out
waiting for the first file during the test run. With the scripts waiting for each screen, the original heading stayed
unchanged and the tag remained intact. A third check confirmed that j followed by q exits while a plugin update holds
the lock. The full just check remains with the maintainer.

The maintainer delegated the full check on 2026-12-14. Clippy flagged a test that called err().expect(). After changing
it to expect_err(), RUST_TEST_THREADS=4 just check passed on arm64 macOS. Formatting, Clippy, the workspace build, 1,306
Rust tests and 11 recipe tests passed. Cargo marked seven child-process test entries as ignored. No tests failed.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Ardent now shares one Tokio runtime across startup, file watching, sync, plugin calls, edits, language servers and
hosted agents. Bounded workers keep blocking calls off the terminal thread. Cancelling a queued edit prevents
publication. If sync fails after a write, Ardent reports the committed change and retries only sync.

The delegated full `RUST_TEST_THREADS=4 just check` passed on arm64 macOS. Formatting, Clippy, the workspace build,
1,306 Rust tests and 11 recipe tests passed. Cargo marked seven child-process entries as ignored. The 72 browser tests
covered stalled services, navigation, terminal restoration and child cleanup. Strict OpenSpec validation passed all 20
items before archive and all 19 afterward. The four updated specs include 15 new scenarios.
<!-- SECTION:FINAL_SUMMARY:END -->
