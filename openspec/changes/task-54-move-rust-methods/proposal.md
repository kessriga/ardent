# Proposal

## Why

TASK-54 lets a reader regroup methods and associated functions without changing which code can call them. Two
`impl Engine<T>` blocks can look identical in the outline even when only one requires `T: Clone`.

## What Changes

- Extend `>rust.move` and `@rust.move` to move one function, with or without a receiver, between existing inherent
  `impl` blocks in the same crate. Offer the same eligible destinations to the outline and hosted agent.
- Require the same resolved type, generic arguments and bounds. When equivalent parameters have different names, rewrite
  only their resolved uses in the function. Reject ambiguous mappings and name capture.
- Keep both blocks, even when the source becomes empty. Preserve the function’s documentation, attributes, receiver,
  signature and body apart from verified repairs.
- Check field access, method calls and qualified calls before and after the move. Review all changes together and return
  the new node path after sync.

Trait members belong to TASK-55. Moving associated constants or types, converting free functions into methods, creating
or deleting blocks, changing bounds and moving across crates are out of scope.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `rust-format` extends Rust Move to compatible inherent implementations and defines which bindings must survive.
- `format-components` allows a provider to propose substitutions for enclosing generic parameters under independent
  verification. Existing components retain their current operations.

## Impact

The Rust format plugin and release package, the component interface and `ardent-format` host, the `ardent-cli` Move
workflow and the `ardent-rust-move` worker change together. The command still takes one destination node path. The
existing grants, review, publication, recovery and sync rules apply. The worker shares the Rust plugin’s
`unicode-normalization` dependency to compare identifiers consistently. The `.ardent/` format stays the same.
