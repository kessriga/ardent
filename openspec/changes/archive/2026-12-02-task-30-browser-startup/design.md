## Context

The browser shares verified format instances across project operations. Decision 8 permits sync to reuse current
structures without instantiating their format plugins.

## Decisions

The CLI starts the terminal before waiting for the sync worker. The worker uses the file walk’s resolved format for each
path, publishes the file list, and prepares one format at a time. Formats already prepared during sync count toward the
total. The format host uses the same instance and optional query preparation hook as a scan.

The terminal browser tracks which paths still need a format. Enter on one of those paths records the requested file.
Moving the selection or leaving the explorer cancels that request. A preparation failure leaves a diagnostic and allows
another open.

On Unix, the terminal browser uses Crossterm’s bounded polling backend and checks stdin for a hangup. The browser owns
terminal restoration and handles a disconnected output stream during teardown.

## Risks

Preparation shares the sync worker. Filesystem changes accumulate until the short startup sequence finishes. A file open
still checks its source hash before using the cached structure.
