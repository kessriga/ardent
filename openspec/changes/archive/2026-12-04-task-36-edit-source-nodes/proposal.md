## Why

A parameter already exposes its written type, yet neither readers nor agents can change it or edit a parameter name. A
written function body needs a text editor that can accept several lines.

## What Changes

Use the tag’s primary source action for the outline edit key. Let the Rust plugin offer a declaration name edit, a
parameter type edit and a body contents edit. The agent can discover and propose the same actions.

## Capabilities

### Modified Capabilities

- `outline-browser` opens the argument editor for the selected source node.
- `source-actions` describes and applies a bounded edit to a declared source range.
- `hosted-agent` includes the granted edits in discovery and plan approval.

## Impact

Tab enters inline property navigation. The Rust component, host and terminal share action identifiers and argument
editor metadata. Existing plugins may omit the optional node edit interface.
