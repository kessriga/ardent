## Why

TASK-29's property viewer repeats declaration details below the list when the reader moves between rows. These hints
take space away from the properties.

## What Changes

Remove the declaration hints. Keep the existing color preview and edit validation. Declaration ownership and project
settings are outside this change.

## Capabilities

### Modified Capabilities

- `outline-browser` shows declaration values without a hint beneath the list.

## Impact

Only the browser presentation changes.
