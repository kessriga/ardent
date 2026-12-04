## Why

The tag catalog shows a blank `show-when-empty` on a function’s `generic-params` child even though the plugin supplies
`false` to its instances. Property viewer titles also leave readers to infer whether a name identifies a tag or a
property.

## What Changes

Show the inherited Boolean when a named child has no scoped override. Use the same value when editing or clearing an
override. Prefix tag names with `#` and property names with `⁘` in property viewer titles.

## Capabilities

### Modified Capabilities

- `format-components` adds optional child type declarations to a format’s layout.
- `outline-browser` shows the effective visibility of tag-defined children and identifies declaration titles.

## Impact

The Rust plugin declares the types of its four named function children. Existing project configuration and plugins
without child type declarations keep their current representation.
