# Scope the properties of a named child

## Why

Expanding `#rust.fn → children → params` lists properties from unrelated project tags. A reader cannot tell which
properties an ordinary parameter list can inherit.

## What Changes

Show the child's editable properties and any defaults already configured for that child, including inherited defaults.

## Capabilities

### Modified Capabilities

- `outline-browser` limits the property list for a named child in a tag definition.

## Impact

The folded tag catalog and the dedicated child editor share this list.
