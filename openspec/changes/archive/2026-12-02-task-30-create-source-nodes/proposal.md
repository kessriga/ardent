# Create source nodes from the outline

## Why

TASK-30 lets a reader add a named Rust function to the selected implementation block. A caller must be able to supply
the entire request in one call, including an agent running without a terminal.

## What Changes

- A tag declares permission to create a particular child type. Callers can discover the permitted action and the ordered
  arguments the format plugin expects for that type.
- The first argument to `create` identifies the child type. The format plugin interprets the remaining arguments. For
  Rust functions, `create rust.fn reset` inserts `fn reset() {}`.
- **BREAKING** for exact type comparisons: Rust implementation blocks acquire the type tag `rust.inherent-impl` or
  `rust.trait-impl`. Both derive from `rust.impl` and retain the structural kind `impl` and their existing node paths.
- Create child opens an inline draft under the selected parent. For an inherent Rust impl, the draft selects the sole
  child type and focuses the function name. Enter submits the request. After sync the outline selects the new child.

## Capabilities

### New Capabilities

- `source-actions` defines discovery, complete requests, permission checks, source writes and rejection behavior.

### Modified Capabilities

- `node-tags` defines how permitted actions reach a node through its type and additional tags.
- `ardent-schemas` defines how a project tag declares permission to create a child type.
- `format-components` lets a format plugin describe creation arguments and propose an insertion.
- `rust-format` distinguishes inherent and trait implementations and defines the named function insertion.
- `outline-browser` lets a reader discover and invoke a permitted source action.

## Impact

This change touches the core tag model, format host and Rust guest, CLI source writer, browser, release package and user
guide. The only source edit in scope is insertion of a named, empty Rust function. TASK-31 owns the wider agent access
model and the rules for move and delete. TASK-33 and TASK-34 own general command discovery and the context menu. TASK-35
covers typing commands inside the outline.
