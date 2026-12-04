# Proposal

## Why

TASK-37 lets a reader or hosted agent remove a complete source node while preserving its surroundings. Removing a Rust
impl or a Markdown section requires knowing which bytes and descendants belong to the selected node.

## What Changes

- Grant the zero-argument `delete-node` action on `#root`. Every type inherits it. Offer it on each enabled source node
  that the owning format plugin can remove atomically.
- Support deletion in both bundled format plugins. Rust functions, impls, structs, modules, Markdown sections and
  individual blocks exercise the general rule.
- Expose Rust attributes and doc comments as outline children. Removing a declaration removes its attached annotations,
  including when ordinary comments occur between them.
- Identify the target and subtree scope in discovery. Ask for confirmation in the outline. Run a reader-approved agent
  step without a second prompt.
- Use `create-node`, `delete-node` and `set-contents` as the action names in the CLI, outline and hosted agent. Preserve
  existing instance restrictions and format plugin compatibility.
- Verify the candidate before replacing the tracked file, sync, and return the surviving parent’s node path. Select that
  parent in the outline.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `node-tags` supplies the inherited grant and its per-instance controls.
- `ardent-schemas` records a disabled delete action in the existing instance restriction list.
- `format-components` lets a plugin describe a deletion extent for a concrete node.
- `rust-format` removes eligible Rust subtrees with their attached syntax and required separators.
- `markdown-format` removes eligible Markdown subtrees according to their outline boundaries.
- `source-actions` discovers, verifies and executes deletion through the shared action host.
- `outline-browser` confirms the selected deletion and selects the surviving parent.
- `hosted-agent` reviews and executes deletion and resolves subsequent steps against surviving nodes.

## Impact

The change touches the format component interface, both bundled guests and packages, the core action and tag model, CLI
action commands, outline action picker and hosted plan executor. It follows decision-12. Moving nodes, deleting files,
repairing references and type-checking the resulting program are outside TASK-37.
