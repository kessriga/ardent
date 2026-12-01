## Why

Every Rust function has five stable part nodes. Rows for absent clauses and empty delimiters make it hard to see which
parts contain code. In the property viewer the reader can inspect the declaration of `type`, but cannot follow its value
to see what `rust.fn` declares.

## What Changes

- Give `root` a Boolean property named `show-when-empty`. Keep ordinary empty nodes visible by default. Configure Rust
  function parts to hide when empty.
- Keep hidden parts in the outline model for links, properties and computed values.
- Let readers unfold tag values and lists in the property viewer with `l`, fold with `h`, and inspect a selected
  property declaration with `p`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `node-tags` defines the inherited visibility property.
- `rust-format` defines which function parts contain displayable source.
- `outline-browser` filters empty rows and presents tag values as a tree.
- `format-components` describes how a format reports empty content and visibility defaults.
- `ardent-schemas` records how a project supplies a visibility value.

## Impact

The Rust package, host, tag definitions, property viewer, navigation and examples change together. Existing anchors
continue to use the same node paths. The original implementation and this revision share TASK-29.
