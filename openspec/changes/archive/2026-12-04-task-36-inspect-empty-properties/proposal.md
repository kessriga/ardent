## Why

Hiding an empty property inline also removes it from the full viewer. A reader who wants to fill in that value must
first change a display setting.

## What Changes

Show every declared property in the full viewer. Apply the empty-property setting only to inline rows.

## Capabilities

### Modified Capabilities

- `outline-browser` keeps empty values available for inspection and editing.
- `node-tags` defines the scope of the empty-property setting.
- `ardent-schemas` describes what a project’s per-property override changes.

## Impact

The CLI supplies the complete set of rows to the TUI. The on-disk settings and the plugin interface stay compatible.
