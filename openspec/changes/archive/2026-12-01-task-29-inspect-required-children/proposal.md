## Why

TASK-29 lets a reader unfold a function's type and see its declared children. Today the viewer stops at each child's
name. When the outline hides an empty `where` child, the reader has no way to inspect its visibility setting.

## What Changes

- Follow a declared child from the function's property viewer to the actual child node and its effective properties.
- Explain how the viewer lists inherited and locally declared properties on a tag definition.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `outline-browser` lets the reader inspect a required child through its parent's type or assigned tag.

## Impact

The viewer uses the existing outline, including hidden nodes. This change adds no project configuration, changes no
source bytes and introduces no stored properties.
