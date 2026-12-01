## Why

TASK-29's example uses the same name for a tag and a child it supplies. Coloring both makes the child look like another
reference to the tag.

## What Changes

Show child names in the row's base style. The set of required children is outside this change.

## Capabilities

### Modified Capabilities

- `outline-browser` distinguishes child names from references to tags.

## Impact

The property viewer and guide change. Existing projects keep their configuration and outlines.
