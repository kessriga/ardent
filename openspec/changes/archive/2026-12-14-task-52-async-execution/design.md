# TASK-52 · Asynchronous execution

## Context

The terminal polls command futures and worker results between input waits. Opening a document can read files, validate
the structure, highlight source and compute properties on that same path. Sync, action previews, saves, language servers
and agent requests each manage their own waiting and shutdown.

The TASK-52 benchmark compared the bundled Rust and Markdown scanners on arm64 macOS. With two Tokio workers, bounded
blocking calls handled 51.9 background scans per second, cooperative Wasmtime calls 45.1 and Rayon 46.2. The cooperative
variant yielded every 100,000 fuel units, as interactive commands do today. In all three cases, the browser probe
acknowledged 99% of keys within 1 ms. A small request for a busy scanner still waited 34–41 ms at the median. Those
figures cover scanner calls and key dispatch. The browser also has to render frames, maintain views and write the cache.
Measure those paths in the application before choosing limits.

## Goals / Non-Goals

- Give every pending operation an owner that can observe completion, request cancellation and account for cleanup.
- Keep terminal input and child process I/O runnable under load. A wait for a lock, response or user decision must
  consume neither a worker thread nor a compute permit.
- Preserve the existing package, authorization, project lock and recovery contracts. Keep scheduling policy internal.
- Leave the number of scanners per format, the guest interfaces and the order of project writes unchanged.

## Decisions

### Own one runtime in the CLI

`ardent-cli` creates one Tokio runtime at the command boundary. The shared `ardent-execution` crate limits blocking work
and tracks requests through shutdown. Tokio supplies timers, channels, subprocess I/O and blocking workers. Separate
runtimes for each subsystem would duplicate those resources and leave shutdown coordination to each caller.

`ardent-tui` owns the browser, drafts, focus and terminal modes on the calling thread. It drives the input future on the
CLI runtime, then dispatches the event outside that future. This also lets a synchronous embedded loader use the runtime
without nesting calls to `block_on`. Pass owned requests and typed results across service boundaries. Move waits out of
synchronous callbacks that currently hold a service mutex through a request. Where a core operation must suspend, use a
runtime-independent future at that boundary. Keep pure validation and transformations synchronous.

A synchronous caller can use an available format scanner directly. If a busy scanner would require blocking inside
another Tokio runtime, the call returns an error. An Ardent worker can suspend until the scanner becomes available.

`ardent-core` retains action and command contracts, including `Interaction`. It imports no Tokio, terminal or Wasmtime
types. `ardent-format` owns guest execution and exposes interruption only for cancellable calls. Both the CLI and
terminal depend on core. Only the CLI connects the terminal to the plugin host.

### Wake the browser on events

In `ardent-tui`, wait for input, resize, signal, disconnect, deadlines and service results together. Use a single
terminal input source per session, including embedded documents. Keep platform-specific input handling behind that
source. Drive command futures with real wakeups. Notify the browser when a command posts a question as well as when it
finishes. A response resumes the original invocation. No project lock or scanner lease spans a reader prompt.

In `ardent-cli`, resolve the initial theme on a worker so the browser can accept input while a user plugin update holds
the package lock. Check User Settings for server changes independently of sync. Register the file watcher before initial
sync. Keep existing event batching, polling fallback, access checks and independent theme refresh. Coalesce bursts while
a sync runs and retain a pending refresh for changes received after the scan began. Bound queues and replace obsolete
progress updates. Keep the final outcome of every accepted write until its owner has handled it.

Associate opens, refreshes and previews with the requesting session, target and revision. Discard obsolete results
before changing focus, replaying queued keys or applying a document. Match the structure to the source hash again on
load. Preserve separate Explorer and document selections. Polling faster would still leave synchronous loads on the
input path.

Give each open a snapshot of the verified plugins. Release the shared lock before file reads and formula evaluation.
Only the latest open can return its caches. Cancel the previous property preview when the reader changes its value. Keep
settings input with the requested scope. Drop it if the open fails or the reader cancels. Require fresh input after
showing a tag deletion or property confirmation. A quit key during single-file startup takes precedence over queued
navigation.

Keep the source reload and tag lookup separate. When both are pending, apply the source first and recheck the selected
node before replaying tag input. Discard queued outline input when focus leaves the pane. A later file open supersedes a
pending settings request. Reserve both the queue slot and the worker stack before handing over a tag draft. If either
reservation fails, the reader keeps the draft and can retry. Opening a local tag draft needs no worker.

Normalize keys before dispatch or buffering. A queued command can open an agent prompt and receive the following text,
including `q`. Stop replay before an unrelated dialog or an approval. After a sibling move, restore the moved node and
its expanded rows in the new outline before replaying another move. After a property save, restore the cursor before
replaying input so a close key dismisses the property list. While a picker waits for choices, redraw on resize and show
pending input. Esc cancels the lookup and drops that input. Ctrl+C quits.

### Separate waiting from computation

The CLI initializes `ardent-execution` once. The CLI, terminal and format host share its bounded queue and Tokio
blocking workers. Each worker runs a local task set. This bounds concurrent native calls even when the caller drops its
handle. Stackful coroutines let a synchronous action callback suspend at a nested scanner, lock or transport wait. The
callback keeps its borrowed state on its own stack. Its worker can run other tasks until Tokio wakes the callback.

This preserves the synchronous action and plugin contracts. It also ties a suspended callback to the worker that started
it. A long native operation on that worker can delay resumption. Yield between files, park before entering a busy
scanner and keep the terminal and child pipe I/O independent of the blocking workers. A watch loop suspends at event
delivery and between batches. Avoid blocking a worker on a channel, timer or child response.

Keep `ardent-format`'s verified scanner reuse by package revision and cache scope (decision-8). Give one call at a time
exclusive access to each store. Preserve fuel, memory limits, query preparation and the existing guest sandbox. Keep
TASK-33's asynchronous Wasmtime calls for interactive commands. Cooperative guest execution alone leaves host
computation and compilation synchronous. Rayon showed no consistent advantage across worker counts.

In `ardent-format`, give each scanner its own Wasmtime engine. Set a future epoch deadline before instantiation and
refresh it before each call. Expose a handle only for the active cancellable scan. Under one short lock, check that the
handle still names the active call before advancing the engine's epoch. Retire the handle under the same lock before
another call can use the store. Cancelling a queued request only removes that request. This prevents a late cancellation
from interrupting the next scan or a protected write. Discard an interrupted instance through the existing trap path.
Preserve the last successful structure and distinguish a requested interruption from an unrelated trap or fuel
exhaustion.

In a paired benchmark, epoch interruption cut the median time from pressing quit to stopping the scan from 35.9 to 0.16
ms. Throughput fell from 44.7 to 40.7 scans per second. Dropping a blocking task handle alone leaves the call running.
Epochs cannot interrupt native compilation or arbitrary filesystem calls. Stop scheduling obsolete work and check
cancellation before and after each such call.

### Preserve authority through publication

`ardent-cli` keeps the operating-system lock on `.ardent/cache/lock` (decision-2 and decision-4). Use nonblocking
acquisition and asynchronous retry for waits, preserving each caller's immediate busy result, deadline or cancellation
policy. Apply the same discipline to package and shared locks. An in-process queue alone cannot coordinate separate
commands.

Keep sync and writes serialized under the existing lock. Recover pending work before ordinary edits and pass the held
lock through post-edit sync. Keep the last good structure on scan failure (decision-7). When final authorization
requires a language server query, await it without occupying a blocking worker. Preserve the lock where publication
requires it. Recheck revisions, grant, resolution inputs and the exact reviewed candidate after the wait, immediately
before replacement. Do not prepare a second rename or grant permission through a command reference.

The browser session keeps unclaimed write results when a draft or dialog closes. After restoring the terminal it
collects those results and returns any failures to the CLI. The CLI reports them before exit. Use the existing
publication evidence, including receipts for reorders that leave source bytes identical. A cancellation flag alone
cannot establish what reached disk.

| State | What the owner does |
| --- | --- |
| Queued or previewing | Withdraw cancellable work, release resources and reject late results. |
| Approved and checking | Recheck authority. Report cancellation only if no write or replayable approval remains. |
| Publication started | Finish the protected step or preserve recovery evidence and report applied and pending work. |
| Committed | Report the committed edit. If sync failed, retry only sync. |

Keep the existing single-file checks without introducing a project lock or cache there. During agent review, explicitly
unlock the project after staging each step so the next step can acquire it immediately. On approval, commit and sync
each step in order and stop on failure. Preserve completed steps when cancelling the remainder (decision-12).

### Own subprocesses through exit

The language server and hosted agent transports in `ardent-cli` each own their child, request IDs, pipe tasks and
deadlines. Serialize writes directly to each pipe. The language server reader can queue four replies. An independent
agent reader can queue 16 lines, so the child can send a large notification while Ardent writes a tool result. If a pipe
write has not finished after 30 seconds, end the request and reap the child. This limits the wait when both pipes and
the queue fill. Keep protocol framing, size limits, capability checks, trusted executable selection and agent
restrictions unchanged. Retire a connection if cancellation leaves a partial frame. Ignore late replies to completed or
cancelled requests. A cancelled write to a pipe must not leave a later request reading the wrong response.

Keep server retirement on settings changes independent of project lock acquisition. Start background language servers
only in the project browser. Esc can hide an agent conversation. Cancelling planning ends that request. Returning to the
outline during an approved plan leaves the plan running.

On quit, stop accepting work and signal pending operations. Restore the terminal before waiting for slow cleanup. Stop
pipe tasks, terminate unresponsive owned children and collect their exit statuses, including startup probes. Account for
started writes and join cleanup before normal exit. Preserve signal handling after terminal restoration and safe
cleanup. A detached worker or a timeout on runtime shutdown cannot guarantee either child cleanup or write recovery.

## Risks / Trade-offs

- A busy format delays another request for that format. Keep unrelated work runnable and measure queue time separately
  from key latency.
- Native calls can delay shutdown. Keep jobs small, retain their handles and test exit with a stalled guest, a held lock
  and full pipes independently.
- Superseded refreshes can hide a write outcome. Route outcomes to the operation owner even when the document changed.
- A queue can deadlock if progress delivery waits on a reader that is closing. Allow progress to coalesce and make
  channel closure unblock producers.

## Migration Plan

1. Establish regression tests for stalls, cancellation and publication. Introduce the CLI runtime and terminal events.
2. Migrate document loads, startup, watching, sync and plugin work. Keep one-shot commands on the same services.
3. Migrate subprocess transports, previews and writes. Remove the old worker paths as each replacement passes its tests.
4. Verify the integrated browser on supported platforms and document blocking work and shutdown in the README.

Each stage keeps a single owner for each operation. Roll back a stage by reverting its caller and service changes
together. Existing binaries can read the same packages, cache and recovery records. No data migration is required.

## Initial limits and evidence

Use two Tokio runtime threads. Use the available parallelism for native callbacks, with a minimum of two workers and a
maximum of four. This leaves another worker available when one is compiling a plugin. The queue holds up to 256
submissions. A suspended callback resumes on its original worker. This limits concurrent execution, but suspended
callbacks still retain their stacks and captured data.

In three mixed-project trials on arm64 macOS, the browser listed all 21 additions while receiving navigation keys. A
subsequent sync rescanned no files. The median of the three runs’ 99th-percentile times to the next terminal output was
5.91 ms. A background redraw can produce that output. The installed binary and the instrumented build used different
optimization settings, so these runs cannot establish a change in throughput.

Keep the scanner mutex in arrival order. Scanner waits stayed below 0.04 ms in the integrated trials. The separate
contention probe recorded waits of 34–41 ms for the same format. Check this again with competing foreground requests
before changing priority. TASK-52 records the workload, CPU time, memory, shutdown times and limitations.
