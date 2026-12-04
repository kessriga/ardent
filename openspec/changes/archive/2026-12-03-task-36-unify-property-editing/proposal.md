## Why

Readers can inspect a granted property on a tag but cannot find it on a function until it has a written value. Editing a
Rust signature also requires a different window from editing other properties.

## What Changes

Show declared empty properties according to their effective `show-when-empty` value. Name the property display flag
`inline`. Use the common property editor to set a granted source property from the outline or property viewer. Simplify
inspection titles and list entries, and remove breadcrumbs and the separate source property window.

Projects may override `show-when-empty` for one plugin-owned property without changing the plugin.

## Impact

Affects property declarations, the outline browser, source action discovery, plugin and host integration, and the
packaged Rust plugin.
