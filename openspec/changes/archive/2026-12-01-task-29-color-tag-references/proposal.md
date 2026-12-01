## Why

TASK-29 assigns colors to project tags. In the property viewer the same tag loses its color, making it harder to follow
a tag from an outline label to its properties or children. In the outline a Markdown checkbox also looks writable until
the reader selects its property row.

## What Changes

Show a tag's assigned color wherever the browser displays a reference to it. Style inline property rows by their edit
target as soon as the reader opens them. Source editing and new tag assignments are outside this change.

## Capabilities

### Modified Capabilities

- `outline-browser` renders tag references consistently and distinguishes writable from read-only rows.

## Impact

The terminal browser uses the current tag definitions and assignments. Source files and project settings retain their
existing formats.
