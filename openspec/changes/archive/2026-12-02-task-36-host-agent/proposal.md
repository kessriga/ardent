# Host an agent in the outline

## Why

TASK-36 lets a reader ask an agent to edit the selected Rust function or create one in the selected block. The reader
needs to see each proposed action before Ardent gives the agent permission to change source.

## What Changes

- Start an OpenAI Codex session from the outline. Support Sign in with ChatGPT through the local Codex App Server. Give
  each request the open project, selected node path and source revision.
- Let the agent find and read complete source files anywhere in the open project while it plans, including files without
  an outline or format plugin. It can also inspect the outline and discover actions. Show the ordered actions, targets
  and arguments in a modal with a Yes/No question at the bottom. Only Yes authorizes execution.
- Give both callers the same primitive actions. Keep `create rust.fn`. Grant `set visibility` on `rust.fn` and
  `set declared-type` on its existing `rust.return` child by default. Expose the return action even when the child is
  hidden.
- Apply and sync each accepted step independently. For “add a function called reset with return type u32 here,” the two
  steps leave `fn reset() -> u32 {}`. Its body is for the reader or agent to fill later.
- Bind the agent to Ardent's project tools. Run the first version with local command execution disabled.

## Capabilities

### New Capabilities

- `hosted-agent` covers sign-in, project reads, selection context, plan approval, ordered execution and isolation.

### Modified Capabilities

- `source-actions` defines shared discovery, revision checks and the source-backed property action.
- `node-tags` resolves property-specific grants for supported targets.
- `format-components` lets a format plugin describe constraints and prepare a bounded property edit.
- `rust-format` supplies the two default grants and maps the values to function source.
- `outline-browser` exposes the same edits to a reader, including edits to an omitted return annotation.

## Impact

The change touches the CLI project host, terminal browser, core action types, format component interface and packaged
Rust guest. Existing create callers and installed scanners retain their behavior. The Codex integration requires a local
App Server for agent sessions. Ordinary outline use stays available without it.

TASK-33 owns higher-level commands. Move, delete, parameter and body edits, compiler checks and local shell support are
outside TASK-36.
