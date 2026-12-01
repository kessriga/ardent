## Why

TASK-29 lets readers choose which project properties appear inline. Readers also need to explain a property, recognize a
tag by color and decide whether empty nodes of a given type should appear.

## What Changes

Allow readers to edit project tag and property descriptions, preview and save a project tag's color, and edit a tag's
empty-node default. Show the reviewer inline in the gauge example. Changes to base tags, value types and extension
permissions are outside this change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `outline-browser` supports these edits from the declaration viewer.

## Impact

The browser uses the existing project configuration keys and edit workflow. The new example default belongs to the
`review.reviewer` declaration.
