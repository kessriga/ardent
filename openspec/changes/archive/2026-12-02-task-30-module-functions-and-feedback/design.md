## Context

Rust inline modules and inherent implementations both enclose their members in braces. Creation already asks the format
plugin for a signature at the selected node. The browser currently removes the progress text when the create worker
finishes.

## Decisions

Grant `create rust.fn` to `rust.mod` and offer the signature only when the selected syntax node has a body. Reuse the
existing identifier checks and insertion logic. Check explicit value declarations in that body. Import resolution and
macro expansion require name resolution beyond the syntax tree.

Read `browser.message_hold_ms` with the other personal browser preferences. Keep a successful result in browser state
across file refreshes. Use a monotonic clock and wake the event loop at expiry so navigation can continue and an idle
terminal clears the confirmation.

## Verification

Run creation against a copy of a tracked Rust example, exercise success and error handling, and verify configured expiry
without further input.
