## Why

A project can choose which tag properties appear inline. A reader inspecting `reviewer: Ada` can see that its
declaration hides it, but must leave the browser to change that setting.

## What Changes

Allow the reader to edit a project-declared property's `visible` field in the declaration viewer. Save the choice in the
project configuration and refresh inline rows.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `outline-browser` gains an edit action on the inline visibility of a project-declared property.

## Impact

The terminal browser, declaration lookup and project configuration writer share this edit. Existing configurations and
node values keep their meaning.
