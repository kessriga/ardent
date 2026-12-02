## Why

Readers want to create a free function inside a Rust module and see that the edit succeeded even when refresh is fast.

## What Changes

- Offer named function creation on inline Rust modules, including the nested modules in the example project.
- Show the created node path in the bottom message bar. Let readers set the duration in their personal configuration.

## Capabilities

### Modified Capabilities

- `rust-format` supports free functions inside inline modules.
- `outline-browser` confirms creation for the configured duration.

## Impact

The Rust guest and its release package change, along with browser preferences and terminal rendering.
