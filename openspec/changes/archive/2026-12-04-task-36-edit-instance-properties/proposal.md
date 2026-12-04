# Edit properties on a concrete node

## Why

The property viewer offers the body action on a child label but leaves a function's empty description and priorities
read-only. A trait method's visibility row also gives the reader little guidance.

## What Changes

Use the outline for primary node edits. Allow first values for writable instance properties and explain function
visibility in the Rust property declaration.

## Capabilities

### Modified Capabilities

- `outline-browser` distinguishes property edits from node edits and accepts missing instance values.

## Impact

The common property editor, tag entry persistence, and bundled Rust declaration metadata change.
