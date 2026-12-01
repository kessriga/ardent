# Proposal

## Why

TASK-29 gives readers a predictable place to find each part of a Rust function, including parts the author omitted. A
project can then attach its own children and properties to the same function while the Rust format plugin keeps control
of what it derives from source.

## What Changes

- Let tags declare named direct children. Applying a tag supplies a missing child even when that child has no
  corresponding source.
- Give `#tag` two Boolean properties, `allow-custom-children` and `allow-custom-properties`. Each controls user
  additions to the tag that carries it. Contributions from the node’s other tags remain independent.
- Set both properties to false on `rust.fn`. The plugin contributes exactly five named children in source order:
  `generic-params`, `params`, `return`, `where`, and `body`. An additional `#review` tag can contribute a sixth child
  and a reviewer property.
- **BREAKING** Group existing generic parameters, inputs and nested items under their respective children. Update
  examples and exact node paths for 0.0.0.
- Source-editing actions, a tag-definition editor and migration of earlier example paths are outside TASK-29.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `node-tags` governs required children, tag composition and permission to extend a declaration.
- `ardent-schemas` describes authored child declarations, extension permissions and the Rust structure example.
- `format-components` lets a format plugin publish its own child declarations and permissions.
- `rust-format` defines the five function children, their contents and their previews.
- `outline` distinguishes a declared name from an anonymous source label when forming a node path.
- `outline-browser` defines selection and preview for a child with no source.

## Impact

The change reaches the core tag and outline models, the format host and Rust guest, sync and the browser. Implementation
includes the packaged Rust component, README, example project and affected snapshots. Existing stored view and computed
properties keep their own declarations.
