## Why

Readers and agents set a function's return type when editing its signature. A separate return node makes them select a
second target for a single value, even when the function has no written return annotation.

## What Changes

- Expose the written return type as an inline, source-backed `return-type` property on `rust.fn`.
- Remove the `return` child and its type tag. Grant `set return-type` on the function by default, including when the
  source omits the annotation.
- Have both the outline and an approved agent plan edit the function directly. Keep one node per input and per generic
  parameter.

## Capabilities

### Modified Capabilities

- `rust-format`, `format-components` and `node-tags` describe the layout, property and its grant.
- `outline`, `ardent-schemas` and `outline-browser` describe paths, stored structure and navigation.
- `source-actions` and `hosted-agent` describe discovery, approval and execution against a function.

## Impact

**Breaking:** The Rust plugin no longer produces `/return` paths. Existing references to that child lose their target.
The function path still identifies the same declaration.
